//! `Controller/SummaryController.php`: the summary of the hours.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, locale, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::SUMMARY;
use crate::entries::{DAY, Filter, Options, Part, Scope, entries};
use crate::report::Report;
use crate::text::{cell, csv, hours, translated, weekdays};

const CLASS: &str = "KimaiPlugin\\ManagementReportsBundle\\Controller\\SummaryController";
/// The days before the last day of the usual period.
const DEFAULT_DAYS: &str = "-30 days";
const DEFAULT_TOP: i64 = 10;
const LEAST_TOP: i64 = 5;
const MOST_TOP: i64 = 25;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], page))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// `parseDate($value, $timezone)`: `Err` for a text that is not a day.
fn day(text: &str, today: &DateTimeImmutable) -> Result<Option<DateTimeImmutable>, ()> {
    if text.is_empty() {
        return Ok(None);
    }
    let zone = today.get_timezone();
    let day = DateTimeImmutable::create_from_format("!Y-m-d", text, Some(&zone));
    // PHP makes the first of March of 31 February.
    let day = day.ok().filter(|day| day.format(DAY) == text);
    day.map(Some).ok_or(())
}

/// The period of the request, and the name of the text of an error.
fn period(
    today: &DateTimeImmutable,
    from: &str,
    to: &str,
) -> Result<([DateTimeImmutable; 2], Option<&'static str>), Thrown> {
    let usual = |to: &DateTimeImmutable| Ok::<_, Thrown>([modify(to, DEFAULT_DAYS)?, to.clone()]);
    let (Ok(from), Ok(to)) = (day(from, today), day(to, today)) else {
        let error = "management_reports.summary.error.invalid_date";
        return Ok((usual(today)?, Some(error)));
    };
    let [first, to] = usual(&to.unwrap_or_else(|| today.clone()))?;
    let from = from.unwrap_or(first);
    if from > to {
        let error = "management_reports.summary.error.date_order";
        return Ok((usual(today)?, Some(error)));
    }
    Ok(([from, to], None))
}

/// `ids($values, $allowed)`: only those that the viewer can select.
fn ids(query: &PhpArray, name: &str, allowed: &[Part]) -> Vec<i64> {
    let values = match query.get(&Key::from(name)) {
        Some(Value::Array(values)) => values.values().cloned().collect(),
        Some(value) => vec![value.clone()],
        None => Vec::new(),
    };
    let mut ids = Vec::new();
    for value in values.iter().filter_map(text) {
        let is_number = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
        let id = to_int(&value.into());
        if is_number && !ids.contains(&id) && allowed.iter().any(|part| part.id == id) {
            ids.push(id);
        }
    }
    ids
}

/// What both pages read of the request.
struct Selection {
    /// The locale of the numbers, which can be another than that of the texts.
    locale: String,
    today: DateTimeImmutable,
    scope: Scope,
    options: Options,
    filter: Filter,
    error: Option<&'static str>,
}

impl Selection {
    /// `resolveFilter($request, $viewer, $options)`, after the attributes
    /// `#[IsGranted]` of the class.
    fn read(services: &Services, request: &RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, "view_reporting")?;
        deny_access_unless_granted(services, SUMMARY)?;
        let viewer = signed_in(services)?;
        let scope = Scope::new(services, &viewer)?;
        let options = Options::new(&services.database, &scope).map_err(throwable)?;
        let field = |name: &str| {
            let value = request.with(|request| request.query().get(name, Value::Null));
            value
                .map(|value| text(&value).unwrap_or_default())
                .map_err(throwable)
        };
        let (from, to) = (field("from")?, field("to")?);
        let query = request.with(|request| request.query().all().clone());
        let top = query.get(&Key::from("top")).filter(|top| !top.is_null());
        let top = top.map_or(DEFAULT_TOP, to_int).clamp(LEAST_TOP, MOST_TOP);
        let load = || {
            let today = DateTimeFactory::for_user(&viewer)?.date("today")?;
            let period = period(&today, &from, &to)?;
            Ok::<_, Thrown>((today, period))
        };
        let (today, ([from, to], error)) = load().map_err(throwable)?;
        let filter = Filter {
            from,
            to,
            users: ids(&query, "users", &options.users),
            customers: ids(&query, "customers", &options.customers),
            projects: ids(&query, "projects", &options.projects),
            activities: ids(&query, "activities", &options.activities),
            top: usize::try_from(top).unwrap_or_default(),
        };
        Ok(Self {
            locale: viewer.locale().to_owned(),
            today,
            scope,
            options,
            filter,
            error,
        })
    }

    /// `presets($viewer)`: the periods of the buttons.
    fn presets(&self) -> Result<PhpArray, Thrown> {
        let today = &self.today;
        let last_month = modify(today, "first day of last month")?;
        let end = modify(&last_month, "last day of this month")?;
        let since = |first: &str| Ok::<_, Thrown>([modify(today, first)?, today.clone()]);
        let presets = [
            ("last_30_days", since(DEFAULT_DAYS)?),
            ("this_month", since("first day of this month")?),
            ("last_month", [last_month, end]),
            ("this_year", since("first day of january this year")?),
            ("last_180_days", since("-180 days")?),
        ];
        let presets = presets.map(|(name, [from, to])| {
            let days = php_array!["from" => from.format(DAY), "to" => to.format(DAY)];
            let name = format!("management_reports.summary.preset.{name}");
            (Key::from(name.as_str()), Value::from(days))
        });
        Ok(presets.into_iter().collect())
    }
}

/// The filter as the template reads it, and as the parameters of an address.
fn values(filter: &Filter) -> (Value, PhpArray) {
    let list = |ids: &[i64]| Value::from(PhpArray::list(ids.iter().copied().map(Value::Int)));
    let top = i64::try_from(filter.top).unwrap_or(MOST_TOP);
    let lists = [
        ("users", list(&filter.users)),
        ("customers", list(&filter.customers)),
        ("projects", list(&filter.projects)),
        ("activities", list(&filter.activities)),
    ];
    let mut query = php_array![
        "from" => filter.from.format(DAY),
        "to" => filter.to.format(DAY),
    ];
    for (name, ids) in &lists {
        query.insert(*name, ids.clone());
    }
    query.insert("top", top.into());
    let fields = [
        ("from", DateTime::object(filter.from.clone())),
        ("to", DateTime::object(filter.to.clone())),
        ("topN", top.into()),
    ];
    let class = "KimaiPlugin\\ManagementReportsBundle\\Model\\SummaryFilter";
    (view_object(class, fields.into_iter().chain(lists)), query)
}

/// `report($request)`.
fn page(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let selection = Selection::read(services, request)?;
    let filter = &selection.filter;
    let load = || {
        let entries = entries(&services.database, &selection.scope, filter)?;
        let report = Report::new(&selection.locale, filter, &entries)?;
        let weekdays = weekdays(&locale(request), "EEEE")?;
        let weekdays = (1..)
            .map(Key::Int)
            .zip(weekdays.into_iter().map(Value::from));
        let (values, query) = values(filter);
        Ok::<_, Thrown>(php_array![
            "report_title" => "management_reports.summary.title",
            "report" => Value::new_object(report),
            "filter" => values,
            "options" => selection.options.value(),
            "error" => selection.error.map_or(Value::Null, Value::from),
            "query" => query,
            "presets" => selection.presets()?,
            "weekdays" => weekdays.collect::<PhpArray>(),
        ])
    };
    let parameters = load().map_err(throwable)?;
    let template = "@ManagementReports/summary.html.twig";
    render(services, request, template, parameters)
}

/// `export($request)`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Selection { scope, filter, .. } = Selection::read(services, request)?;
    let entries = entries(&services.database, &scope, &filter).map_err(throwable)?;
    let titles = [
        "date",
        "customer",
        "project",
        "activity",
        "user",
        "hours",
        "billable",
        "description",
    ];
    let titles = translated(locale(request), titles)?;
    let [yes, no] = translated(locale(request), ["yes", "no"])?;
    let rows = entries.into_iter().map(|entry| {
        let billable = if entry.billable { &yes } else { &no };
        vec![
            entry.date.format(DAY),
            entry.customer.name.clone(),
            entry.project_label(),
            entry.activity.name,
            entry.user.name,
            cell(hours(entry.duration)),
            billable.clone(),
            entry.description,
        ]
    });
    let days = [&filter.from, &filter.to].map(|day| day.format(DAY));
    let name = format!("kimai_hours_summary_{}_{}.csv", days[0], days[1]);
    csv(&name, titles.to_vec(), rows)
}
