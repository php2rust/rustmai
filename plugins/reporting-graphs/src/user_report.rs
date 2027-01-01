//! `Controller/UserPeriodController.php` and
//! `Controller/UserQuarterController.php`: the work of one user in a period
//! of any length, and in a quarter.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, sent_form, template_file};
use kimai_rs::controller::{Body, action, deny_access_unless_granted, find, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_day, end_of_month, start_of_month};
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::reporting::statistic::{Statistic, Unit};
use kimai_rs::reporting::user::rows_in;
use kimai_rs::repository::query::Viewer;
use kimai_rs::repository::statistic::StatisticQuery;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::user::user_interface::user_value;

use crate::SEE_OWN;
use crate::form::{PERIOD_BY_USER_FORM, QUARTER_BY_USER_FORM};
use crate::period::{DATE_RANGE, DAY, Days, part, quarter_end, quarter_start};
use crate::work::bounds;

const PERIOD_CLASS: &str = "KimaiPlugin\\ReportingGraphsBundle\\Controller\\UserPeriodController";
const QUARTER_CLASS: &str = "KimaiPlugin\\ReportingGraphsBundle\\Controller\\UserQuarterController";

/// The attribute of the request with the days that the page shows. The charts
/// above it read them.
const PERIOD_ATTRIBUTE: &str = "_reporting_graphs_period";

/// `LAST_SAFE_MONTH_DAY`: each month has this day.
const LAST_DAY_OF_ALL_MONTHS: i64 = 28;

pub(crate) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let class = |class: &str, method: &str, show: Body, export: Body| {
        Class::new(class)
            .with_method(action(services, class, method, vec![], show))
            .with_method(action(services, class, "export", vec![], export))
    };
    [
        class(PERIOD_CLASS, "periodByUser", show_period, export_period),
        class(QUARTER_CLASS, "quarterByUser", show_quarter, export_quarter),
    ]
}

/// `getStatisticDataRaw()` of the plugin does not name the signed-in user, so
/// the teams of the records do not matter.
pub(crate) fn everything(viewer: Viewer) -> Viewer {
    Viewer {
        sees_all_data: true,
        ..viewer
    }
}

/// The form of a report and what the user sent with it.
struct Sent {
    form: Value,
    sum_type: Value,
    /// The user of the report with the id.
    user: (i64, Value),
}

/// Reads the form. Without a user in it, the report is about the signed-in
/// user.
fn sent(
    services: &Services,
    request: &RequestHandle,
    form: &str,
    values: &Values,
) -> Result<Sent, Throwable> {
    let can_select_user = services.is_granted("view_other_timesheet")?
        && services.is_granted("view_other_reporting")?;
    let options = php_array!["include_user" => can_select_user];
    let form = sent_form(services, request, form, values, options)?;
    let current = signed_in(services)?;
    let selected = values.get("user");
    let selected_id = selected
        .as_object()
        .map(id)
        .transpose()
        .map_err(throwable)?;
    let user = if let Some(id) = selected_id.filter(|id| *id != current.id()) {
        (id, selected)
    } else {
        // The template compares it with `app.user`.
        let user = services.user()?;
        (current.id(), user.as_ref().map_or(Value::Null, user_value))
    };
    Ok(Sent {
        form: view_object(&form.create_view(None).map_err(throwable)?),
        sum_type: values.get("sumType"),
        user,
    })
}

/// The values of the form before the user sends it.
fn first_values(services: &Services, name: &str, value: Value) -> Result<Values, Throwable> {
    let current = signed_in(services)?;
    Ok(Values::of(php_array![
        name => value,
        "user" => Value::Object(find(services, USER, current.id())?),
        "sumType" => "duration",
    ]))
}

/// The table of a report.
struct Table<'a> {
    begin: &'a DateTimeImmutable,
    end: &'a DateTimeImmutable,
    /// What a column stands for.
    column: Unit,
    /// What the query sums up.
    unit: Unit,
}

/// The values that both reports have.
fn parameters(
    services: &Services,
    sent: Sent,
    table: &Table<'_>,
    is_export: bool,
) -> Result<PhpArray, Throwable> {
    let viewer = services.viewer(&signed_in(services)?)?;
    let users = [sent.user];
    let query = StatisticQuery {
        unit: table.unit,
        begin: table.begin,
        end: table.end,
        users: &users,
        project: None,
        viewer: &everything(viewer),
    };
    let rows = rows_in(&services.database, &query, table.column).map_err(throwable)?;
    let [(_, user)] = users;
    let period = Statistic::new(table.column, table.begin, table.end, user.clone());
    Ok(php_array![
        "decimal" => is_export,
        "dataType" => sent.sum_type,
        "form" => sent.form,
        "period" => Value::from(period.map_err(throwable)?),
        "rows" => rows,
        "user" => user,
        "begin" => DateTime::object(table.begin.clone()),
        "end" => DateTime::object(table.end.clone()),
    ])
}

/// `getData($request, $quarters, $export)` of the quarter.
fn quarter(
    services: &Services,
    request: &RequestHandle,
    is_export: bool,
) -> Result<PhpArray, Throwable> {
    deny_access_unless_granted(services, SEE_OWN)?;
    let dates = DateTimeFactory::for_user(&signed_in(services)?).map_err(throwable)?;
    let first = dates.date("now").and_then(|now| quarter_start(&now));
    let first = first.map_err(throwable)?;
    let values = first_values(services, "date", DateTime::object(first.clone()))?;
    let sent = sent(services, request, QUARTER_BY_USER_FORM, &values)?;
    let date = date_of(&values.get("date")).unwrap_or(first);
    let table = Table {
        begin: &quarter_start(&date).map_err(throwable)?,
        end: &quarter_end(&date).map_err(throwable)?,
        column: Unit::Month,
        unit: Unit::Month,
    };
    let mut parameters = parameters(services, sent, &table, is_export)?;
    parameters.insert("report_title", "quarter.report_user".into());
    parameters.insert("box_id", "user-quarter-reporting-box".into());
    parameters.insert("export_route", "report_user_quarter_export".into());
    Ok(parameters)
}

/// `quarterByUser($request, $quarters)`.
fn show_quarter(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = quarter(services, request, false)?;
    let template = "@ReportingGraphs/report_by_user_quarter.html.twig";
    render(services, request, template, parameters)
}

/// `export($request, $quarters)`.
fn export_quarter(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = quarter(services, request, true)?;
    let template = "reporting/report_by_user_year_export.html.twig";
    template_file(services, request, template, parameters, "user-quarterly")
}

/// `getDays($range, $bounds, $factory)`: an empty range is for all days with
/// work.
fn days_of(
    services: &Services,
    dates: &DateTimeFactory,
    range: DateRange,
    user: i64,
) -> Result<Days, Throwable> {
    let now = dates.date("now").map_err(throwable)?;
    let [begin, end] = match range {
        DateRange {
            begin: Some(begin),
            end: Some(end),
        } => [begin, end],
        _ => match bounds(&services.database, &[user]).map_err(throwable)? {
            Some(days) => days,
            None => [
                start_of_month(&now).map_err(throwable)?,
                end_of_month(&now).map_err(throwable)?,
            ],
        },
    };
    Days::of(dates, &begin, &end).map_err(throwable)
}

/// A period with its table.
struct Period {
    days: Days,
    is_per_month: bool,
    parameters: PhpArray,
}

/// `getData($request, $builder, $repository, $export)` of the period.
fn period(
    services: &Services,
    request: &RequestHandle,
    is_export: bool,
) -> Result<Period, Throwable> {
    deny_access_unless_granted(services, SEE_OWN)?;
    let dates = DateTimeFactory::for_user(&signed_in(services)?).map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;
    let month = DateRange {
        begin: Some(start_of_month(&now).map_err(throwable)?),
        end: Some(end_of_month(&now).map_err(throwable)?),
    };
    let values = first_values(services, DATE_RANGE, Value::new_object(month))?;
    let sent = sent(services, request, PERIOD_BY_USER_FORM, &values)?;
    let range = DateRange::of(&values.get(DATE_RANGE)).unwrap_or_default();
    let days = days_of(services, &dates, range, sent.user.0)?;
    let is_per_month = days.is_per_month().map_err(throwable)?;
    let is_grouped = is_per_month && part(&days.begin, "j") <= LAST_DAY_OF_ALL_MONTHS;
    let unit = |is_month| if is_month { Unit::Month } else { Unit::Day };
    let table = Table {
        begin: &days.begin,
        end: &end_of_day(&days.end).map_err(throwable)?,
        column: unit(is_per_month),
        unit: unit(is_grouped),
    };
    let mut parameters = parameters(services, sent, &table, is_export)?;
    for (name, value) in [
        ("report_title", "period.report_user".into()),
        ("box_id", "user-period-reporting-box".into()),
        ("first_day", DateTime::object(days.begin.clone())),
        ("last_day", DateTime::object(days.end.clone())),
        ("per_month", is_per_month.into()),
        ("export_route", "report_user_period_export".into()),
    ] {
        parameters.insert(name, value);
    }
    Ok(Period {
        days,
        is_per_month,
        parameters,
    })
}

/// `periodByUser($request, $builder, $repository, $navigator)`.
fn show_period(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Period {
        days,
        mut parameters,
        ..
    } = period(services, request, false)?;
    let shown = [&days.begin, &days.end].map(|day| day.format(DAY).into());
    let query = request.with_mut(|request| {
        let attributes = request.attributes_mut();
        attributes.set(PERIOD_ATTRIBUTE, PhpArray::list(shown).into());
        request.query().all().clone()
    });
    let [previous, next] = days.neighbors(&query).map_err(throwable)?;
    parameters.insert("previous_query", previous.into());
    parameters.insert("next_query", next.into());
    let template = "@ReportingGraphs/report_by_user_period.html.twig";
    render(services, request, template, parameters)
}

/// The days that the page of a request shows.
pub(crate) fn shown_days(request: &RequestHandle, dates: &DateTimeFactory) -> Option<Days> {
    let days = request.with(|request| request.attributes().get(PERIOD_ATTRIBUTE, Value::Null));
    let Value::Array(days) = days else {
        return None;
    };
    let day = |index| {
        let day = days.get(&Key::Int(index))?.to_php_string()?;
        dates.date(&day.to_string_lossy()).ok()
    };
    Some(Days {
        begin: day(0)?,
        end: day(1)?,
    })
}

/// `export($request, $builder, $repository)`.
fn export_period(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let period = period(services, request, true)?;
    let template = if period.is_per_month {
        "reporting/report_by_user_year_export.html.twig"
    } else {
        "reporting/report_by_user_data.html.twig"
    };
    template_file(
        services,
        request,
        template,
        period.parameters,
        "user-period",
    )
}
