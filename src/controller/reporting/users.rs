//! `src/Controller/Reporting/ReportUsersWeekController.php`,
//! `ReportUsersMonthController.php` and `ReportUsersYearController.php`: the
//! work of all users.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::user::user_interface::user_value;

use super::super::entity_pages::signed_in;
use super::super::{action, deny_access_unless_granted, render};
use super::{Period, Values, sent_form, template_file};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{id, read, related};
use crate::error::throwable;
use crate::reporting::statistic::Statistic;
use crate::repository::statistic::{StatisticQuery, by_user};
use crate::repository::user::find_for_report;
use crate::services::Services;
use crate::timesheet::record::elements;

pub(super) fn class(services: &Arc<Services>, period: Period) -> Class {
    let class = format!(
        "App\\Controller\\Reporting\\ReportUsers{}Controller",
        period.name()
    );
    let report = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
        show(services, request, period)
    };
    let report = action(services, &class, "report", vec![], report);
    let export = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
        export(services, request, period)
    };
    let export = action(services, &class, "export", vec![], export);
    Class::new(&class).with_method(report).with_method(export)
}

/// `report()`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
) -> Result<Response, Throwable> {
    let template = match period {
        Period::Week | Period::Month => "reporting/report_user_list.html.twig",
        Period::Year => "reporting/report_user_list_monthly.html.twig",
    };
    let parameters = parameters(services, request, period)?;
    render(services, request, template, parameters)
}

/// `export()`: the report as an XLSX file.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
) -> Result<Response, Throwable> {
    let template = match period {
        Period::Week | Period::Month => "reporting/report_user_list_export.html.twig",
        Period::Year => "reporting/report_user_list_monthly_export.html.twig",
    };
    let parameters = parameters(services, request, period)?;
    let name = format!("users-{}ly", period.name().to_lowercase());
    template_file(services, request, template, parameters, &name)
}

/// The users of the report with their ids: those of the selected team, or all.
///
/// # Errors
///
/// What the database reports.
pub fn users(services: &Services, team: &Value) -> Result<Vec<(i64, Value)>, Throwable> {
    let viewer = services.viewer(&signed_in(services)?)?;
    let members = team.as_object().map(|team| {
        let mut members = Vec::new();
        for member in elements(&read(team, "members")?)? {
            if let Some(user) = related(&member, "user")? {
                members.push(id(&user)?);
            }
        }
        Ok::<_, Thrown>(members)
    });
    let members = members.transpose().map_err(throwable)?;
    let manager = services.database.manager().map_err(throwable)?;
    let users = find_for_report(manager, &viewer, members.as_deref()).map_err(throwable)?;
    let users = users.into_iter();
    users
        .map(|user| Ok((id(&user).map_err(throwable)?, Value::Object(user))))
        .collect()
}

/// `getData($request, $statisticService, $userRepository)`.
fn parameters(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
) -> Result<PhpArray, Throwable> {
    deny_access_unless_granted(services, "report:other")?;
    let current = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let first = period.first(&dates).map_err(throwable)?;
    let values = Values::new(first.clone(), Value::Null);
    let form = sent_form(
        services,
        request,
        period.users_form(),
        &values,
        PhpArray::new(),
    )?;
    // With an error in the form, the page shows all users of today.
    let is_valid = form.is_valid().map_err(throwable)?;
    let (date, team) = if is_valid {
        (values.get("date"), values.get("team"))
    } else {
        (Value::Null, Value::Null)
    };
    let date = if date.is_null() {
        DateTime::object(first)
    } else {
        date
    };
    let range = period.range(&dates, &date).map_err(throwable)?;
    let users = users(services, &team)?;
    let project = values.get("project");
    let project = project.as_object().map(id).transpose().map_err(throwable)?;
    let mut statistics = if users.is_empty() {
        Vec::new()
    } else {
        let query = StatisticQuery {
            unit: period.unit(),
            begin: &range.begin,
            end: &range.end,
            users: &users,
            project,
            viewer: &services.viewer(&current)?,
        };
        by_user(&services.database, &query).map_err(throwable)?
    };
    let has_data = !statistics.is_empty();
    if !has_data {
        let user = services.user()?.as_ref().map_or(Value::Null, user_value);
        let empty = Statistic::new(period.unit(), &range.begin, &range.end, user);
        statistics.push(empty.map_err(throwable)?);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let (name, attribute) = match period {
        Period::Week | Period::Month => (period.name().to_lowercase(), "days"),
        Period::Year => (period.name().to_lowercase(), "months"),
    };
    Ok(php_array![
        "period_attribute" => attribute,
        "dataType" => values.get("sumType"),
        "report_title" => format!("report_{name}ly_users"),
        "box_id" => format!("{name}ly-user-list-reporting-box"),
        "export_route" => format!("report_{name}ly_users_export"),
        "form" => view_object(&view),
        "decimal" => false,
        "subReportDate" => date,
        "subReportRoute" => format!("report_user_{name}"),
        "stats" => PhpArray::list(statistics.into_iter().map(Value::from)),
        "hasData" => has_data,
    ])
}
