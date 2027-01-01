//! `Controller/CalendarFeedController.php`: the absences and the public
//! holidays for the calendar of Kimai.

use std::sync::Arc;

use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::numbers;
use crate::contract::{Contract, is_weekend};
use crate::ics::day_after;
use crate::model::{DAY, Status};
use crate::page::{Page, json};
use crate::working_time::PUBLIC_HOLIDAY;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Controller\\CalendarFeedController";
const TEXT_COLOR: &str = "var(--tblr-body-color)";
/// The class of an absence that nobody approved yet.
const REQUESTED: &str = "opacity-50";
/// The most days of a request.
const MAX_DAYS: &str = "+400 days";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(numbers(services, CLASS, "absences", &[], absences))
        .with_method(numbers(
            services,
            CLASS,
            "publicHolidays",
            &[],
            public_holidays,
        ))
}

fn bad_request(message: &str) -> Throwable {
    HttpException::bad_request(HttpArgs::message(message)).throwable()
}

/// `parseDate($value)`: a date of the address.
fn date(page: &Page<'_>, name: &str, default: &str) -> Result<String, Throwable> {
    let sent = page
        .request
        .with(|request| request.query().get(name, Value::Null));
    let sent = sent.map_err(throwable)?;
    let sent = sent
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if sent.is_empty() {
        let today = DateTimeImmutable::now();
        let day = modify(&today, default).map_err(throwable)?;
        return Ok(day.format(DAY));
    }
    let day = sent.get(..10).unwrap_or(&sent);
    let date = DateTimeImmutable::create_from_format("!Y-m-d", day, None);
    match date {
        Ok(date) if date.format(DAY) == day => Ok(day.to_owned()),
        _ => Err(bad_request("Invalid date")),
    }
}

/// `parseRange($request)`.
fn range(page: &Page<'_>) -> Result<[String; 2], Throwable> {
    let start = date(page, "start", "first day of this month")?;
    let end = date(page, "end", "last day of this month")?;
    let last = utc_date(&start).and_then(|start| modify(&start, MAX_DAYS));
    if end < start || end > last.map_err(throwable)?.format(DAY) {
        return Err(bad_request("Invalid date range"));
    }
    Ok([start, end])
}

/// An event with the colors of its kind.
fn event(mut values: PhpArray, kind: &str) -> Value {
    values.insert("backgroundColor", format!("var(--kimai-{kind}-bg)").into());
    values.insert("borderColor", format!("var(--kimai-{kind})").into());
    values.insert("textColor", TEXT_COLOR.into());
    values.into()
}

/// `absences()`.
fn absences(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, super::absence::PERMISSION)?;
    let [from, to] = range(&page)?;
    let user = &page.access.user;
    let store = page.store();
    let contract = Contract::new(store, user).map_err(throwable)?;
    let mut events = Vec::new();
    for absence in store.visible(&[user.id()], &from, &to).map_err(throwable)? {
        let id = absence.id.unwrap_or_default();
        let mut title = page.text(&absence.kind.label())?;
        let is_requested = absence.status == Status::Requested;
        if is_requested {
            let status = page.text("holiday.absence.status.requested")?;
            title = format!("{title} ({status})");
        }
        let classes = is_requested.then_some(Value::from(REQUESTED));
        let ranges = contract.ranges(&absence).map_err(throwable)?;
        let ranges = ranges
            .iter()
            .filter(|[start, end]| end.format(DAY) >= from && start.format(DAY) <= to);
        for (part, [start, end]) in (1..).zip(ranges) {
            let part: i64 = part;
            let values = php_array![
                "id" => format!("absence-{id}-{part}"),
                "title" => title.as_str(),
                "start" => start.format(DAY),
                "end" => day_after(end).map_err(throwable)?,
                "allDay" => true,
                "classNames" => PhpArray::list(classes.clone()),
            ];
            events.push(event(values, absence.kind.icon()));
        }
    }
    json(PhpArray::list(events).into(), 200)
}

/// `publicHolidays()`.
fn public_holidays(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, "IS_AUTHENTICATED_REMEMBERED")?;
    let [from, to] = range(&page)?;
    let store = page.store();
    let group = crate::contract::group_of(store, &page.access.user).map_err(throwable)?;
    let holidays = match group {
        Some(group) => store.holidays(group.id, &from, &to).map_err(throwable)?,
        None => Vec::new(),
    };
    let mut events = Vec::new();
    for holiday in holidays {
        if is_weekend(&utc_date(&holiday.date).map_err(throwable)?) {
            continue;
        }
        let values = php_array![
            "id" => format!("ph-{}", holiday.id),
            "title" => holiday.name,
            "start" => holiday.date,
            "allDay" => true,
        ];
        events.push(event(values, PUBLIC_HOLIDAY));
    }
    json(PhpArray::list(events).into(), 200)
}
