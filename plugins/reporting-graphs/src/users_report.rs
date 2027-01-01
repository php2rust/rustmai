//! `Controller/ReportUsersQuarterController.php`: the work of all users in a
//! quarter.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, sent_form, template_file, users};
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::id;
use kimai_rs::error::throwable;
use kimai_rs::reporting::statistic::{Statistic, Unit};
use kimai_rs::repository::statistic::{StatisticQuery, by_user};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::user::user_interface::user_value;

use crate::SEE_OTHERS;
use crate::form::QUARTERLY_USER_LIST_FORM;
use crate::period::{quarter_end, quarter_start};
use crate::routes::USER_QUARTER;
use crate::user_report::everything;

const CLASS: &str = "KimaiPlugin\\ReportingGraphsBundle\\Controller\\ReportUsersQuarterController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], report))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// `getData($request)`.
fn parameters(services: &Services, request: &RequestHandle) -> Result<PhpArray, Throwable> {
    deny_access_unless_granted(services, SEE_OTHERS)?;
    let current = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let first = dates.date("now").and_then(|now| quarter_start(&now));
    let first = first.map_err(throwable)?;
    let values = Values::of(php_array![
        "date" => DateTime::object(first.clone()),
        "team" => Value::Null,
        "project" => Value::Null,
        "sumType" => "duration",
    ]);
    let form = QUARTERLY_USER_LIST_FORM;
    let form = sent_form(services, request, form, &values, PhpArray::new())?;
    // With an error in the form, the page shows all users of this quarter.
    let (date, team) = if form.is_valid().map_err(throwable)? {
        (date_of(&values.get("date")), values.get("team"))
    } else {
        (None, Value::Null)
    };
    let date = date.unwrap_or(first);
    let begin = quarter_start(&date).map_err(throwable)?;
    let end = quarter_end(&date).map_err(throwable)?;
    let users = users(services, &team)?;
    let project = values.get("project");
    let project = project.as_object().map(id).transpose().map_err(throwable)?;
    let mut statistics = if users.is_empty() {
        Vec::new()
    } else {
        let query = StatisticQuery {
            unit: Unit::Month,
            begin: &begin,
            end: &end,
            users: &users,
            project,
            viewer: &everything(services.viewer(&current)?),
        };
        by_user(&services.database, &query).map_err(throwable)?
    };
    let has_data = !statistics.is_empty();
    if !has_data {
        let user = services.user()?.as_ref().map_or(Value::Null, user_value);
        let empty = Statistic::new(Unit::Month, &begin, &end, user);
        statistics.push(empty.map_err(throwable)?);
    }
    let view = form.create_view(None).map_err(throwable)?;
    Ok(php_array![
        "report_title" => "quarter.report_users",
        "subReportDate" => DateTime::object(begin),
        "user_report_route" => USER_QUARTER,
        "period_attribute" => "months",
        "dataType" => values.get("sumType"),
        "box_id" => "quarterly-user-list-reporting-box",
        "export_route" => "report_quarterly_users_export",
        "decimal" => false,
        "form" => view_object(&view),
        "stats" => PhpArray::list(statistics.into_iter().map(Value::from)),
        "hasData" => has_data,
    ])
}

/// `report($request)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request)?;
    let template = "@ReportingGraphs/report_users_quarter.html.twig";
    render(services, request, template, parameters)
}

/// `export($request)`: the report as an XLSX file.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request)?;
    let template = "reporting/report_user_list_monthly_export.html.twig";
    template_file(services, request, template, parameters, "users-quarterly")
}
