//! `Toolbox/BreakTimeCheckToolGER.php`: the rules of Germany for the breaks
//! and for the working time of a day.

use std::collections::BTreeMap;

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use crate::week::Weeks;
use crate::work::DAY;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
/// A shorter time between two records is not a break.
const SHORTEST_BREAK: i64 = 15 * MINUTE;

/// The errors of each day with a record.
pub(crate) type Errors = BTreeMap<String, Vec<String>>;

/// What the rules need from a record.
struct Record {
    /// The day of the begin.
    day: String,
    begin: DateTimeImmutable,
    end: Option<DateTimeImmutable>,
    duration: i64,
}

/// Adds an error to a day, if the day does not have it.
fn add_once(errors: &mut Errors, day: &str, message: &str) {
    let errors = errors.entry(day.to_owned()).or_default();
    if !errors.iter().any(|known| known == message) {
        errors.push(message.to_owned());
    }
}

fn add(errors: &mut Errors, day: &str, message: &str) {
    let errors = errors.entry(day.to_owned()).or_default();
    errors.push(message.to_owned());
}

/// `checkSixHoursWithoutBreak()`.
fn check_block(records: &[Record], errors: &mut Errors, message: &str) {
    let (mut last, mut block) = ("", [0, 0]);
    for record in records {
        let Some(end) = &record.end else {
            continue;
        };
        let begin = record.begin.get_timestamp();
        if last != record.day || block[1] + 30 * MINUTE <= begin {
            last = &record.day;
            block[0] = begin;
        }
        block[1] = end.get_timestamp();
        if block[1] - block[0] > 6 * HOUR {
            add_once(errors, &record.day, message);
        }
    }
}

/// `checkHoursBreak()`: more than `work` seconds need `pause` seconds.
fn check_break(records: &[Record], errors: &mut Errors, [work, pause]: [i64; 2], message: &str) {
    let mut days: BTreeMap<String, [i64; 3]> = BTreeMap::new();
    for record in records {
        let Some(end) = &record.end else {
            continue;
        };
        let end = end.get_timestamp();
        let sums = days.entry(record.day.clone()).or_insert([0, 0, i64::MAX]);
        let found = record.begin.get_timestamp().saturating_sub(sums[2]);
        sums[0] += record.duration;
        if found >= SHORTEST_BREAK {
            sums[1] += found;
        }
        sums[2] = end;
        if sums[0] > work && sums[1] < pause {
            add_once(errors, &record.day, message);
        }
    }
}

/// `checkMoreThanTenHours()`.
fn check_long_day(records: &[Record], errors: &mut Errors, message: &str) {
    let mut days: BTreeMap<&str, i64> = BTreeMap::new();
    for record in records {
        let sum = days.entry(&record.day).or_default();
        *sum += record.duration;
        if *sum > 10 * HOUR {
            add(errors, &record.day, message);
        }
    }
}

/// `checkElevenHoursBreak()`: the time between two days of work.
fn check_night(records: &[Record], errors: &mut Errors, [open, short]: [&str; 2]) {
    for pair in records.windows(2) {
        let [record, next] = pair else {
            continue;
        };
        let Some(end) = &record.end else {
            add(errors, &next.day, open);
            continue;
        };
        if let Some(next_end) = &next.end {
            let pause = next.begin.get_timestamp() - end.get_timestamp();
            if pause.abs() < 11 * HOUR && end.format(DAY) < next_end.format(DAY) {
                add(errors, &next.day, short);
            }
        }
    }
}

/// `checkBreakTime($timesheets)`. The records are those of one user, by their
/// begin. `customer` has the days off.
pub(crate) fn check(
    weeks: &Weeks<'_>,
    timesheets: &[Timesheet],
    customer: Option<i64>,
) -> Result<Errors, Thrown> {
    let (mut records, mut days_off) = (Vec::new(), Vec::new());
    for timesheet in timesheets {
        let Some(begin) = timesheet.begin()? else {
            continue;
        };
        let day = begin.format(DAY);
        let of = timesheet.customer()?;
        let of = of.as_ref().map(id_of).transpose()?.flatten();
        if customer.is_some() && of == customer {
            days_off.push(day);
        } else {
            records.push(Record {
                day,
                begin,
                end: timesheet.end()?,
                duration: timesheet.duration()?.unwrap_or_default(),
            });
        }
    }
    let text = |name: &str| weeks.translated(&format!("error.{name}"));
    let mut errors = Errors::new();
    let errors_of = &mut errors;
    check_block(&records, errors_of, &text("six_hours_without_stop_break")?);
    let six = [6 * HOUR, 30 * MINUTE];
    check_break(&records, errors_of, six, &text("six_hours_without_break")?);
    let nine = [9 * HOUR, 45 * MINUTE];
    check_break(
        &records,
        errors_of,
        nine,
        &text("nine_hours_without_break")?,
    );
    check_long_day(&records, errors_of, &text("more_than_ten_hours_worked")?);
    let night = [
        &*text("no_end_date")?,
        &*text("less_than_eleven_hours_off")?,
    ];
    check_night(&records, errors_of, night);
    let sunday = text("work_on_sunday")?;
    for record in records
        .iter()
        .filter(|record| record.begin.format("w") == "0")
    {
        add(errors_of, &record.day, &sunday);
    }
    let free_day = text("work_offdays")?;
    for record in records
        .iter()
        .filter(|record| days_off.contains(&record.day))
    {
        add_once(errors_of, &record.day, &free_day);
    }
    for record in records {
        errors.entry(record.day).or_default();
    }
    Ok(errors)
}
