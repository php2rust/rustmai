//! `Repository/ReportRepository.php` and the records of
//! `Controller/WeekReportController.php`.

use kimai_rs::date_time_factory::{in_utc, modify};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::repository::query::{Order, TimesheetQuery};
use kimai_rs::repository::timesheet;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use crate::breaks::{Errors, check};
use crate::settings::{BREAK_CHECKS, FREE_DAYS_CUSTOMER};
use crate::week::Weeks;
use crate::work::{DAY, date, field, number, string};

/// The time in a week for each project and for each text.
const TIMES: &str = include_str!("times.sql");

/// `DailyStatistic`: the time on each day of a week.
#[derive(Debug, Clone)]
struct Days(Vec<(DateTimeImmutable, i64)>);

/// The days from the first one to the last one.
pub(crate) fn days(
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let (mut days, mut day) = (Vec::new(), begin.clone());
    while day <= *end {
        let next = modify(&day, "+1 day")?;
        days.push(day);
        day = next;
    }
    Ok(days)
}

impl Days {
    /// Adds the time of a day. A day after the week, which the time zone of a
    /// record can give, counts as the day before.
    fn add(&mut self, day: &str, seconds: i64) -> Result<(), Thrown> {
        for day in [day.to_owned(), modify(&date(day)?, "-1 day")?.format(DAY)] {
            let found = self.0.iter_mut().find(|(date, _)| date.format(DAY) == day);
            if let Some((_, sum)) = found {
                *sum += seconds;
                break;
            }
        }
        Ok(())
    }

    fn value(&self) -> Value {
        let days = self.0.iter().map(|(date, seconds)| {
            let date = DateTime::object(date.clone());
            php_array!["date" => date, "duration" => *seconds].into()
        });
        php_array!["days" => PhpArray::list(days)].into()
    }
}

/// The time with the same title.
struct Line {
    title: Value,
    seconds: i64,
    days: Days,
    details: Vec<Self>,
}

impl Line {
    fn new(title: Value, week: &[DateTimeImmutable]) -> Self {
        Self {
            title,
            seconds: 0,
            days: Days(week.iter().map(|day| (day.clone(), 0)).collect()),
            details: Vec::new(),
        }
    }

    /// The line with this title, which can be new.
    fn of<'a>(lines: &'a mut Vec<Self>, title: Value, week: &[DateTimeImmutable]) -> &'a mut Self {
        let known = lines.iter().position(|line| line.title == title);
        let position = known.unwrap_or_else(|| {
            lines.push(Self::new(title, week));
            lines.len() - 1
        });
        &mut lines[position]
    }

    fn add(&mut self, day: &str, seconds: i64) -> Result<(), Thrown> {
        self.seconds += seconds;
        self.days.add(day, seconds)
    }

    fn value(&self) -> Value {
        let details = self.details.iter();
        let details = details.map(|line| (text(&line.title).unwrap_or_default(), line.value()));
        let mut lines = PhpArray::new();
        for (title, line) in details {
            lines.insert(title.as_str(), line);
        }
        lines.ksort();
        php_array![
            "duration" => self.seconds,
            "days" => self.days.value(),
            "details" => lines,
        ]
        .into()
    }
}

/// `getDailyStatistic($user, $begin, $end)`.
pub(crate) fn times(
    database: &RequestDatabase,
    user: i64,
    [begin, end]: [&DateTimeImmutable; 2],
) -> Result<PhpArray, Thrown> {
    let week = days(begin, end)?;
    let rows = database.rows(TIMES, &php_array![in_utc(begin)?, in_utc(end)?, user])?;
    let mut lines = Vec::new();
    for row in rows {
        let (day, seconds) = (string(&row, "date"), number(&row, "duration"));
        let line = Line::of(&mut lines, field(&row, "title").clone(), &week);
        line.add(&day, seconds)?;
        // PHP also has no key that is null.
        let description = text(field(&row, "description")).unwrap_or_default();
        Line::of(&mut line.details, description.into(), &week).add(&day, seconds)?;
    }
    let mut report = PhpArray::new();
    for line in &lines {
        report.insert(text(&line.title).unwrap_or_default().as_str(), line.value());
    }
    Ok(report)
}

fn name(entity: Option<&Object>) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| read(entity, "name"))
}

/// A record as the template reads it.
fn record(timesheet: &Timesheet, errors: &Errors) -> Result<Option<Value>, Thrown> {
    let (Some(begin), Some(end)) = (timesheet.begin()?, timesheet.end()?) else {
        return Ok(None);
    };
    let day = begin.format(DAY);
    let errors = errors.get(&day).into_iter().flatten();
    let errors = errors.map(|error| Value::from(error.as_str()));
    let value = php_array![
        "error" => PhpArray::list(errors),
        "date" => day,
        "begin" => begin.format("H:i"),
        "end" => end.format("H:i"),
        "duration" => timesheet.duration()?.unwrap_or_default(),
        "customerName" => name(timesheet.customer()?.as_ref())?,
        "projectName" => name(timesheet.project()?.as_ref())?,
        "activityName" => name(timesheet.activity()?.as_ref())?,
        "description" => read(timesheet.object(), "description")?,
    ];
    Ok(Some(value.into()))
}

/// `getTimesheets($user, $begin, $end)`: the records and the errors of each
/// day.
pub(crate) fn records(
    weeks: &Weeks<'_>,
    user: i64,
    [begin, end]: [&DateTimeImmutable; 2],
) -> Result<[PhpArray; 2], Thrown> {
    let mut query = TimesheetQuery::new(None);
    query.user = Some(user);
    (query.begin, query.end) = (Some(begin.clone()), Some(end.clone()));
    query.base.order = Order::Ascending;
    let found = timesheet::find_all(weeks.database, &query)?;
    let found: Vec<_> = found.into_iter().map(Timesheet::from_object).collect();
    let settings = weeks.settings;
    let errors = if !settings.has(BREAK_CHECKS) || settings.is_filled(BREAK_CHECKS) {
        let customer = settings.text(FREE_DAYS_CUSTOMER).parse().ok();
        check(weeks, &found, customer.filter(|id| *id > 0))?
    } else {
        Errors::new()
    };
    let records = found.iter().map(|timesheet| record(timesheet, &errors));
    let records: Vec<_> = records.collect::<Result<_, _>>()?;
    let errors = errors.into_iter().map(|(day, errors)| {
        let errors = PhpArray::list(errors.into_iter().map(Value::from));
        (Key::from(day.as_str()), errors.into())
    });
    Ok([
        PhpArray::list(records.into_iter().flatten()),
        errors.collect(),
    ])
}
