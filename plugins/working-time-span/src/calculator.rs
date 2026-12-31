//! `Service/TimeSpanCalculator.php`: the time from the first begin to the last
//! end of the records that belong together, without their breaks.

use std::collections::{BTreeMap, HashMap};

use kimai_rs::date_time_factory::{in_utc, modify, start_of_day, utc_date};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Thrown, php_array};

const DATE: &str = "Y-m-d";

/// The limits in seconds.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    /// A shorter gap between two records is also working time.
    pub gap: i64,
    /// A longer record does not count.
    pub duration: i64,
}

/// A record, or the rest of the records of the day before.
#[derive(Clone, Copy)]
struct Entry {
    begin: i64,
    end: i64,
    pause: i64,
}

/// Records that follow each other.
struct Span {
    begin: i64,
    end: i64,
    entries: Vec<Entry>,
}

impl Span {
    /// The time without the breaks, which can be negative.
    fn duration(&self) -> i64 {
        self.end - self.begin - pauses(&self.entries)
    }
}

/// `sumBreaksFromEntries($entries)`.
fn pauses(entries: &[Entry]) -> i64 {
    entries.iter().map(|entry| entry.pause).sum()
}

/// The records of a day, with the time zone of the last end.
struct Day {
    zone: DateTimeZone,
    entries: Vec<Entry>,
}

impl Day {
    fn latest_end(&self) -> Option<i64> {
        self.entries.iter().map(|entry| entry.end).max()
    }
}

type Days = BTreeMap<String, Day>;

/// `loadTimesheets($user, $year, $maxDuration)`, `filterByMaxDuration()` and
/// `groupByStartDay()`: the day is that in the time zone of the record.
fn load(
    database: &RequestDatabase,
    user: i64,
    [first, last]: [&DateTimeImmutable; 2],
    longest: i64,
) -> Result<Days, Thrown> {
    let begin = modify(first, &format!("-{longest} seconds"))?;
    let end = modify(last, &format!("+1 day -1 second +{longest} seconds"))?;
    let rows = database.rows(
        "SELECT start_time, end_time, timezone, break FROM kimai2_timesheet \
         WHERE end_time IS NOT NULL AND start_time >= ? AND start_time <= ? AND `user` = ? \
         ORDER BY start_time, id",
        &php_array![in_utc(&begin)?, in_utc(&end)?, user],
    )?;
    let mut days = Days::new();
    for row in &rows {
        let value = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let date = |name| utc_date(&text(&value(name)).unwrap_or_default());
        let (begin, end) = (date("start_time")?, date("end_time")?);
        let entry = Entry {
            begin: begin.get_timestamp(),
            end: end.get_timestamp(),
            pause: to_int(&value("break")),
        };
        if entry.end - entry.begin > longest {
            continue;
        }
        let zone = DateTimeZone::new(&text(&value("timezone")).unwrap_or_default());
        let zone = zone.unwrap_or_else(|_| begin.get_timezone());
        let day = days.entry(begin.set_timezone(&zone).format(DATE));
        let day = day.or_insert_with(|| Day {
            zone: zone.clone(),
            entries: Vec::new(),
        });
        if day.latest_end().is_none_or(|latest| latest < entry.end) {
            day.zone = zone;
        }
        day.entries.push(entry);
    }
    Ok(days)
}

/// Midnight at the begin of a day.
fn midnight(day: &str, zone: &DateTimeZone) -> Option<i64> {
    let date = DateTimeImmutable::create_from_format("!Y-m-d", day, Some(zone));
    Some(date.ok()?.get_timestamp())
}

/// `reassignOverlappingEntries($groupedByDay, $gapTolerance)`: records after
/// midnight that follow a record of the day before belong to that day.
fn reassign(days: &mut Days, gap: i64) -> Result<(), Thrown> {
    let names: Vec<_> = days.keys().cloned().collect();
    let mut previous: Option<(String, i64, DateTimeZone)> = None;
    for name in names {
        if let Some((day_before, latest, zone)) = &mut previous
            && next_day(day_before)? == name
            && midnight(&name, zone).is_some_and(|midnight| *latest > midnight)
        {
            let mut moved = Vec::new();
            let is_empty = if let Some(day) = days.get_mut(&name) {
                day.entries.retain(|entry| {
                    let belongs = entry.begin - *latest <= gap;
                    if belongs {
                        *latest = entry.end.max(*latest);
                        moved.push(*entry);
                    }
                    !belongs
                });
                day.entries.is_empty()
            } else {
                false
            };
            if let Some(day) = days.get_mut(day_before) {
                day.entries.extend(moved);
            }
            if is_empty {
                days.remove(&name);
                continue;
            }
        }
        previous = days.get(&name).and_then(|day| {
            let latest = day.latest_end()?;
            Some((name, latest, day.zone.clone()))
        });
    }
    Ok(())
}

/// The day after a day.
fn next_day(day: &str) -> Result<String, Thrown> {
    Ok(modify(&utc_date(day)?, "+1 day")?.format(DATE))
}

/// `mergeEntriesToSpans($entries, $gapTolerance)`.
fn spans(mut entries: Vec<Entry>, gap: i64) -> Vec<Span> {
    entries.sort_by_key(|entry| entry.begin);
    let mut spans: Vec<Span> = Vec::new();
    for entry in entries {
        match spans.last_mut() {
            Some(span) if entry.begin - span.end <= gap => {
                span.end = span.end.max(entry.end);
                span.entries.push(entry);
            }
            _ => spans.push(Span {
                begin: entry.begin,
                end: entry.end,
                entries: vec![entry],
            }),
        }
    }
    spans
}

/// `processOvernightSplits()`: a span that ends too long after midnight ends
/// with the last record before this limit. The rest belongs to the next day.
fn split(span: Span, midnight: i64, longest: i64) -> (Span, Option<Entry>) {
    let limit = midnight + longest;
    if span.end <= limit {
        return (span, None);
    }
    let ends = span.entries.iter().map(|entry| entry.end);
    let Some(point) = ends.filter(|end| *end <= limit).max() else {
        return (span, None);
    };
    let (before, after): (Vec<_>, Vec<_>) =
        span.entries.iter().partition(|entry| entry.end <= point);
    let rest = (!after.is_empty()).then(|| Entry {
        begin: point,
        end: span.end,
        pause: pauses(&after),
    });
    let first = Span {
        begin: span.begin,
        end: point,
        entries: before,
    };
    (first, rest)
}

/// `calculateForYear($user, $year)`: the seconds of the days with records.
/// `first` and `last` are the first and the last day of the year.
pub(crate) fn times(
    database: &RequestDatabase,
    user: i64,
    [first, last]: [&DateTimeImmutable; 2],
    limits: Limits,
) -> Result<HashMap<String, i64>, Thrown> {
    let mut days = load(database, user, [first, last], limits.duration)?;
    // A day whose records belong to the day before has the time zero.
    let mut times: HashMap<_, _> = days.keys().map(|day| (day.clone(), 0)).collect();
    reassign(&mut days, limits.gap)?;

    let mut rest: Vec<Entry> = Vec::new();
    let mut date = start_of_day(&modify(first, "-1 day")?)?;
    let end = modify(last, "+1 day")?;
    while date <= end {
        let name = date.format(DATE);
        date = modify(&date, "+1 day")?;
        let mut entries = std::mem::take(&mut rest);
        entries.extend(days.remove(&name).into_iter().flat_map(|day| day.entries));
        if entries.is_empty() {
            continue;
        }
        let mut total = 0;
        for span in spans(entries, limits.gap) {
            let (span, next) = split(span, date.get_timestamp(), limits.duration);
            total += span.duration();
            rest.extend(next);
        }
        times.insert(name, total.max(0));
    }
    Ok(times)
}
