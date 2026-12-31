//! `Controller/MissingHoursReportController.php`.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, locale, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation::php::csv::fputcsv;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::period::Period;
use crate::row::{Row, all_rows, duration, hours, tracked};

const CLASS: &str = "KimaiPlugin\\MissingHoursBundle\\Controller\\MissingHoursReportController";
/// The route and the right have the same name.
pub(crate) const NAME: &str = "missing_hours_report";
const CSV_TITLES: [&str; 6] = [
    "user",
    "email",
    "missing_hours.csv.expected_hours",
    "missing_hours.csv.actual_hours",
    "missing_hours.csv.difference_hours",
    "status",
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], report))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// `resolvePeriod($request, $viewer)`: the period and the name of the text of
/// an error. The last week is the usual period.
fn period_of(
    today: &DateTimeImmutable,
    from: &str,
    to: &str,
) -> Result<(Period, Option<&'static str>), Thrown> {
    let last_week = Period::last_week(today)?;
    if from.is_empty() && to.is_empty() {
        return Ok((last_week, None));
    }
    Ok(match Period::of_texts(from, to, &today.get_timezone()) {
        Ok(Some(period)) => (period, None),
        Ok(None) => (last_week, Some("missing_hours.error.invalid_date")),
        Err(_) => (last_week, Some("missing_hours.error.range_order")),
    })
}

/// What both pages read.
struct Report {
    today: DateTimeImmutable,
    period: Period,
    error: Option<&'static str>,
    only_missing: bool,
    rows: Vec<Row>,
}

impl Report {
    fn read(services: &Services, request: &RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, "view_reporting")?;
        deny_access_unless_granted(services, NAME)?;
        let viewer = signed_in(services)?;
        let field = |name: &str| {
            let value = request.with(|request| request.query().get(name, Value::Null));
            value.map_err(throwable)
        };
        let [from, to] = [field("from")?, field("to")?].map(|day| text(&day).unwrap_or_default());
        let only_missing = text(&field("all")?).is_none_or(|all| all != "1");
        let load = || {
            let today = DateTimeFactory::for_user(&viewer)?.date("today")?;
            let (period, error) = period_of(&today, &from, &to)?;
            let (database, permissions) = (&services.database, &services.permissions);
            let users = tracked(database, Some((permissions, &viewer)))?;
            Ok::<_, Thrown>(Self {
                rows: all_rows(database, &users, &period, only_missing)?,
                today,
                period,
                error,
                only_missing,
            })
        };
        load().map_err(throwable)
    }

    /// `presets($viewer)`: the periods of the buttons.
    fn presets(&self) -> Result<PhpArray, Thrown> {
        let mut presets = php_array![
            "missing_hours.period.last_week" => Period::last_week(&self.today)?.value(),
            "missing_hours.period.last_month" => Period::last_month(&self.today)?.value(),
        ];
        if let Some(period) = Period::this_month(&self.today)? {
            let label = "missing_hours.period.this_month_to_yesterday";
            presets.insert(label, period.value());
        }
        Ok(presets)
    }
}

/// `report($request)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = Report::read(services, request)?;
    let missing: Vec<_> = report.rows.iter().filter(|row| row.is_missing()).collect();
    let total: i64 = missing.iter().map(|row| -row.difference()).sum();
    let count = i64::try_from(missing.len()).unwrap_or(i64::MAX);
    let parameters = php_array![
        "report_title" => "missing_hours.report.title",
        "period" => report.period.value(),
        "rows" => PhpArray::list(report.rows.iter().map(Row::value)),
        "only_missing" => report.only_missing,
        "error" => report.error.map_or(Value::Null, Value::from),
        "missing_count" => count,
        "total_missing" => duration(total),
        "average_missing" => duration(total.checked_div(count).unwrap_or_default()),
        "presets" => report.presets().map_err(throwable)?,
    ];
    render(
        services,
        request,
        "@MissingHours/report.html.twig",
        parameters,
    )
}

/// `export($request)`: a file with commas.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = Report::read(services, request)?;
    let translator = RequestTranslator::new(locale(request));
    let titles = CSV_TITLES.map(|key| {
        let text = translator.trans(Some(key.as_bytes()), &PhpArray::new(), None, None);
        text.map(|text| text.as_bytes().to_vec())
    });
    let titles: Result<Vec<_>, _> = titles.into_iter().collect();
    let mut file = fputcsv(&titles.map_err(throwable)?, b',', b'"', b"\n");
    let number = |seconds| text(&hours(seconds).into()).unwrap_or_default();
    for row in &report.rows {
        let status = if row.is_missing() { "MISSING" } else { "OK" };
        let cells = [
            row.name.clone(),
            row.email.clone().unwrap_or_default(),
            number(row.expected),
            number(row.actual),
            number(row.difference()),
            status.to_owned(),
        ];
        file.extend(fputcsv(&cells.map(String::into_bytes), b',', b'"', b"\n"));
    }
    let [from, to] = report.period.days();
    let name = format!("attachment; filename=\"kimai_missing_hours_{from}_{to}.csv\"");
    let headers = [
        ("Content-Type", "text/csv; charset=utf-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}
