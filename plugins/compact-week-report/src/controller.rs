//! `Controller/CompactWeekController.php`.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::reporting::statistic::Unit;
use kimai_rs::repository::find_by_ids;
use kimai_rs::repository::statistic::{StatisticQuery, Work, by_work};
use kimai_rs::repository::user::find_by_identifier;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

const CLASS: &str = "KimaiPlugin\\CompactWeekBundle\\Controller\\CompactWeekController";
const DATE: &str = "Y-m-d";
const DAYS: usize = 7;

/// `ROUNDING_MODES`: the names in the address, the minutes, and if a time is
/// always rounded up.
const ROUNDING_MODES: [(&str, i64, bool); 7] = [
    ("none", 0, false),
    ("nearest_15", 15, false),
    ("nearest_30", 30, false),
    ("nearest_60", 60, false),
    ("up_15", 15, true),
    ("up_30", 30, true),
    ("up_60", 60, true),
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "report", vec![], report))
}

/// `roundDuration($seconds, $roundingMinutes, $roundUp)`.
const fn round_duration(seconds: i64, minutes: i64, is_up: bool) -> i64 {
    if minutes <= 0 {
        return seconds;
    }
    let interval = minutes * 60;
    if is_up {
        return (seconds + interval - 1).div_euclid(interval) * interval;
    }
    seconds.signum() * ((seconds.abs() + interval / 2) / interval) * interval
}

/// What the address of the page selects.
struct Selection {
    date: Option<String>,
    is_decimal: bool,
    rounding: (&'static str, i64, bool),
}

impl Selection {
    fn of(request: &Request) -> Result<Self, Throwable> {
        let query = request.query();
        let text = |name: &str, default: &str| {
            let value = query.get_string(name, default).map_err(throwable)?;
            Ok::<_, Throwable>(value.to_string_lossy().into_owned())
        };
        let date = text("date", "")?;
        let decimal = text("decimal", "1")?.trim().to_lowercase();
        let rounding = text("rounding", "none")?;
        let mut modes = ROUNDING_MODES.into_iter();
        Ok(Self {
            date: Some(date).filter(|date| !date.is_empty()),
            is_decimal: ["1", "true", "on", "yes"].contains(&&*decimal),
            rounding: modes
                .find(|(name, ..)| *name == rounding)
                .unwrap_or(ROUNDING_MODES[0]),
        })
    }
}

/// The line of a project.
struct Row {
    /// The names of the customer and of the project, for the order.
    names: [Vec<u8>; 2],
    project: Object,
    durations: [i64; DAYS],
}

/// The name as `strcasecmp()` compares it.
fn compared(entity: &Object) -> Result<Vec<u8>, Thrown> {
    Ok(read_text(entity, "name")?.to_ascii_lowercase().into_bytes())
}

impl Row {
    fn new(
        work: &Work,
        project: &Object,
        days: &[String],
        selection: &Selection,
    ) -> Result<Self, Thrown> {
        let (_, minutes, is_up) = selection.rounding;
        let mut durations = [0; DAYS];
        for (duration, day) in durations.iter_mut().zip(days) {
            let dates = work.activities.iter().flat_map(|(_, found)| &found.dates);
            let dates = dates.filter(|date| date.date.format(DATE) == *day);
            // The totals are the sums of the rounded times.
            let sum = dates.map(|date| date.total.duration).sum();
            *duration = round_duration(sum, minutes, is_up);
        }
        let customer = related(project, "customer")?;
        let customer = customer.as_ref().map(compared).transpose()?;
        Ok(Self {
            names: [customer.unwrap_or_default(), compared(project)?],
            project: project.clone(),
            durations,
        })
    }

    fn total(&self) -> i64 {
        self.durations.iter().sum()
    }
}

/// The values with the days as their keys.
fn by_day(days: &[String], values: impl IntoIterator<Item = Value>) -> Value {
    let days = days.iter().map(|day| Key::from(&**day));
    days.zip(values).collect::<PhpArray>().into()
}

/// The lines of the projects in the order of their names.
fn rows(
    services: &Services,
    user: &User,
    entity: &Value,
    [begin, end]: [&DateTimeImmutable; 2],
    days: &[String],
    selection: &Selection,
) -> Result<Vec<Row>, Throwable> {
    let database = &services.database;
    let manager = database.manager().map_err(throwable)?;
    let query = StatisticQuery {
        unit: Unit::Day,
        begin,
        end,
        users: &[(user.id(), entity.clone())],
        project: None,
        viewer: &services.viewer(user)?,
    };
    let found = by_work(database, &query).map_err(throwable)?;
    let mut rows = Vec::new();
    for work in &found {
        let customer = [("entity.customer", "customer")];
        let projects = find_by_ids(manager, PROJECT, &[work.project], &customer);
        for project in projects.map_err(throwable)? {
            rows.push(Row::new(work, &project, days, selection).map_err(throwable)?);
        }
    }
    rows.sort_by(|one, other| one.names.cmp(&other.names));
    Ok(rows)
}

/// `report($request)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    deny_access_unless_granted(services, "report:user")?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let selection = request.with(Selection::of)?;
    let now = dates.date("now").map_err(throwable)?;
    let zone = now.get_timezone();
    let date = selection
        .date
        .as_ref()
        .and_then(|date| DateTimeImmutable::create_from_format(DATE, date, Some(&zone)).ok());
    let date = date.unwrap_or(now);
    let begin = dates.start_of_week(&date).map_err(throwable)?;
    let end = dates.end_of_week(&date).map_err(throwable)?;
    let move_week = |modifier| modify(&begin, modifier).map_err(throwable);

    let mut days = Vec::new();
    let mut day = begin.clone();
    while days.len() < DAYS {
        let next = modify(&day, "+1 day").map_err(throwable)?;
        days.push(std::mem::replace(&mut day, next));
    }
    let names: Vec<_> = days.iter().map(|day| day.format(DATE)).collect();
    let manager = services.database.manager().map_err(throwable)?;
    let entity = find_by_identifier(manager, user.username()).map_err(throwable)?;
    let entity = entity.map_or(Value::Null, Value::Object);
    let rows = rows(services, &user, &entity, [&begin, &end], &names, &selection)?;
    let totals = (0..DAYS).map(|day| rows.iter().map(|row| row.durations[day]).sum());
    let totals: Vec<i64> = totals.collect();
    let values = rows.iter().map(|row| {
        Value::from(php_array![
            "project" => Value::Object(row.project.clone()),
            "durations" => by_day(&names, row.durations.map(Value::Int)),
            "total" => row.total(),
        ])
    });
    let parameters = php_array![
        "report_title" => "report_compact_week",
        "rounding" => selection.rounding.0,
        "user" => entity,
        "current" => DateTime::object(begin.clone()),
        "begin" => DateTime::object(begin.clone()),
        "end" => DateTime::object(end),
        "previous" => DateTime::object(move_week("-1 week")?),
        "next" => DateTime::object(move_week("+1 week")?),
        "decimal" => selection.is_decimal,
        "days" => by_day(&names, days.into_iter().map(DateTime::object)),
        "rows" => PhpArray::list(values),
        "grandTotal" => totals.iter().sum::<i64>(),
        "dayTotals" => by_day(&names, totals.into_iter().map(Value::Int)),
    ];
    render(
        services,
        request,
        "@CompactWeek/report.html.twig",
        parameters,
    )
}
