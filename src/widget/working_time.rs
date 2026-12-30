//! `src/Widget/Type/PaginatedWorkingTimeChart.php` and
//! `DailyWorkingTimeChart.php`: the times of the user in a week.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use super::{Context, Widget, merged};
use crate::date_time_factory::{end_of_month, modify, start_of_day, start_of_month};
use crate::doctrine::entity::{id, text};
use crate::repository::timesheet_statistic::{duration, stopped_records};
use crate::timesheet::record::Timesheet;
use crate::twig::functions::unique_id;
use crate::twig::object::view_object;

/// A week as `format()` gives it, or as an address has it.
struct Week {
    year: i64,
    number: i64,
}

impl Week {
    fn of(options: &PhpArray) -> Result<Self, Thrown> {
        let number = |name: &str, message: &str| match options.get(&Key::from(name)) {
            Some(value @ (Value::Int(_) | Value::String(_))) => Ok(to_int(value)),
            _ => Err(Thrown::new("App\\Widget\\WidgetException", message, 0)),
        };
        Ok(Self {
            year: number("year", "Invalid year given")?,
            number: number("week", "Invalid week given")?,
        })
    }

    /// The Monday of the week.
    fn monday(&self, now: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
        let day = now.set_iso_date(self.year, self.number, 1);
        start_of_day(&day.map_err(|error| thrown(&error))?)
    }
}

/// `getLastWeekInYear($year)`.
fn last_week(now: &DateTimeImmutable, year: i64) -> Result<i64, Thrown> {
    let day = now.set_iso_date(year, 53, number(now, "N"));
    let day = day.map_err(|error| thrown(&error))?;
    Ok(if day.format("W") == "53" { 53 } else { 52 })
}

/// The number that `format()` gives.
fn number(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

/// `PaginatedWorkingTimeChart`: a chart with links to the weeks before and
/// after.
pub(super) struct PaginatedChart;

impl Widget for PaginatedChart {
    fn id(&self) -> &'static str {
        "PaginatedWorkingTimeChart"
    }

    fn title(&self) -> &'static str {
        "stats.yourWorkingHours"
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        6
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_own_timesheet"]
    }

    fn template(&self) -> &'static str {
        "widget/widget-paginatedworkingtimechart.html.twig"
    }

    fn options(&self, context: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut options = options.clone();
        let kind = options.get(&Key::from("type")).and_then(text);
        if !kind.is_some_and(|kind| ["bar", "line"].contains(&kind.as_str())) {
            options.insert("type", "bar".into());
        }
        let now = context.dates.date("now")?;
        for (name, format) in [("year", "o"), ("week", "W")] {
            if !options.contains_key(&Key::from(name)) {
                options.insert(name, now.format(format).into());
            }
        }
        Ok(options)
    }

    fn data(&self, context: &Context<'_>, options: &PhpArray) -> Result<Value, Thrown> {
        let week = Week::of(options)?;
        let (dates, manager) = (&context.dates, context.manager()?);
        let now = dates.date("now")?;
        let monday = week.monday(&now)?;
        let begin = dates.start_of_week(&monday)?;
        let end = dates.end_of_week(&begin)?;
        // The first week can start in the year before.
        let month = if week.number == 1 { &monday } else { &begin };
        let year = [
            dates.date(&format!("01 january {} 00:00:00", week.year))?,
            dates.date(&format!("31 december {} 23:59:59", week.year))?,
        ];
        let day = [dates.date("00:00:00")?, dates.date("23:59:59")?];
        let in_month = [start_of_month(&begin)?, end_of_month(&begin)?];
        let worked = |range: [DateTimeImmutable; 2]| {
            duration(&manager, &Some(range.into()), Some(context.user.id()))
        };
        Ok(php_array![
            "begin" => DateTime::object(begin.clone()),
            "end" => DateTime::object(end.clone()),
            "dateYear" => week.year,
            "thisMonth" => DateTime::object(month.clone()),
            "lastWeekInYear" => last_week(&now, week.year)?,
            "lastWeekInLastYear" => last_week(&now, week.year - 1)?,
            "day" => worked(day)?,
            "week" => worked([begin, end])?,
            "month" => worked(in_month)?,
            "year" => worked(year)?,
        ]
        .into())
    }
}

/// `DailyWorkingTimeChart`: the chart itself.
pub(super) struct DailyChart;

/// The records of a day with one project and one activity.
struct Work {
    customer: Option<i64>,
    project: Object,
    activity: Object,
    duration: i64,
}

impl Work {
    fn value(&self) -> Value {
        php_array![
            "project" => Value::Object(self.project.clone()),
            "activity" => Value::Object(self.activity.clone()),
            "duration" => self.duration,
        ]
        .into()
    }

    fn ids(&self) -> Result<(i64, i64), Thrown> {
        Ok((id(&self.project)?, id(&self.activity)?))
    }
}

/// `Day`: a day with its records.
struct Day {
    date: DateTimeImmutable,
    duration: i64,
    billable: i64,
    work: Vec<Work>,
}

impl Day {
    /// The object for the template.
    fn value(&self) -> Value {
        view_object(
            "App\\Model\\Statistic\\Day",
            [
                ("getDay", DateTime::object(self.date.clone())),
                ("getTotalDuration", self.duration.into()),
                ("getTotalDurationBillable", self.billable.into()),
                (
                    "getDetails",
                    PhpArray::list(self.work.iter().map(Work::value)).into(),
                ),
            ],
        )
    }

    fn add(&mut self, record: &Timesheet) -> Result<(), Thrown> {
        let duration = record.stored_duration()?.unwrap_or_default();
        self.duration += duration;
        if record.is_billable()? {
            self.billable += duration;
        }
        let (Some(project), Some(activity)) = (record.project()?, record.activity()?) else {
            return Ok(());
        };
        let customer = crate::doctrine::entity::related(&project, "customer")?;
        let customer = customer.as_ref().map(id).transpose()?;
        let mut work = Work {
            customer,
            project,
            activity,
            duration: 0,
        };
        let ids = work.ids()?;
        for known in &mut self.work {
            if known.customer == work.customer && known.ids()? == ids {
                known.duration += duration;
                return Ok(());
            }
        }
        work.duration = duration;
        self.work.push(work);
        Ok(())
    }
}

/// An option that is a date, or the text of one.
fn date_option(
    options: &PhpArray,
    name: &str,
    zone: &str,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(value) = options.get(&Key::from(name)) else {
        return Ok(None);
    };
    if let Value::String(text) = value {
        let zone = DateTimeZone::new(zone).map_err(|error| thrown(&error))?;
        let date = DateTimeImmutable::new(&text.to_string_lossy(), Some(&zone));
        return date.map(Some).map_err(|error| thrown(&error));
    }
    Ok(date_of(value))
}

/// `getPreparedData($user, $begin, $end)`: each day of the time.
fn days(
    context: &Context<'_>,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<BTreeMap<String, Day>, Thrown> {
    let key = |date: &DateTimeImmutable| date.format("Ymd");
    let mut days = BTreeMap::new();
    let (first, mut date) = (key(begin), end.clone());
    while key(&date) >= first {
        let day = Day {
            date: date.clone(),
            duration: 0,
            billable: 0,
            work: Vec::new(),
        };
        days.insert(key(&date), day);
        date = modify(&date, "-1 day")?;
    }
    let manager = context.manager()?;
    for record in stopped_records(&manager, begin, end, context.user.id())? {
        let record = Timesheet::from_object(record);
        // A record with another time zone can have a day that is not here.
        let day = record.begin()?.and_then(|begin| days.get_mut(&key(&begin)));
        if let Some(day) = day {
            day.add(&record)?;
        }
    }
    Ok(days)
}

impl Widget for DailyChart {
    fn id(&self) -> &'static str {
        "DailyWorkingTimeChart"
    }

    fn title(&self) -> &'static str {
        "stats.yourWorkingHours"
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        5
    }

    fn is_internal(&self) -> bool {
        true
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_own_timesheet"]
    }

    fn template(&self) -> &'static str {
        "widget/widget-dailyworkingtimechart.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let defaults = php_array![
            "begin" => Value::Null,
            "end" => Value::Null,
            "color" => "",
            "type" => "bar",
            "id" => unique_id("DailyWorkingTimeChart_"),
        ];
        Ok(merged(defaults, options))
    }

    fn data(&self, context: &Context<'_>, options: &PhpArray) -> Result<Value, Thrown> {
        let zone = context.user.timezone();
        let begin = match date_option(options, "begin", zone)? {
            Some(date) => date,
            None => context.dates.start_of_week(&context.dates.date("now")?)?,
        };
        let end = match date_option(options, "end", zone)? {
            Some(date) => date,
            None => context.dates.end_of_week(&begin)?,
        };
        let days = days(context, &begin, &end)?;
        let mut activities = PhpArray::new();
        for work in days.values().flat_map(|day| &day.work) {
            let (project, activity) = work.ids()?;
            let entry = php_array![
                "activity" => Value::Object(work.activity.clone()),
                "project" => Value::Object(work.project.clone()),
            ];
            activities.insert(format!("{project}_{activity}").as_str(), entry.into());
        }
        Ok(php_array![
            "activities" => activities,
            "data" => PhpArray::list(days.values().map(Day::value)),
        ]
        .into())
    }
}
