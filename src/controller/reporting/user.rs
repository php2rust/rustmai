//! `src/Controller/Reporting/UserWeekController.php`, `UserMonthController.php`
//! and `UserYearController.php`: the work of one user.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::super::calendar::Profile;
use super::super::entity_pages::signed_in;
use super::super::timesheet_form::find;
use super::super::{action, deny_access_unless_granted, render};
use super::{Period, Values, sent_form, template_file};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::reporting::statistic::Statistic;
use crate::reporting::user::rows;
use crate::repository::statistic::StatisticQuery;
use crate::services::Services;

pub(super) fn class(services: &Arc<Services>, period: Period) -> Class {
    let name = period.name();
    let class = format!("App\\Controller\\Reporting\\User{name}Controller");
    let report = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
        show(services, request, period)
    };
    let method = format!("{}ByUser", name.to_lowercase());
    let report = action(services, &class, &method, vec![], report);
    let export = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
        export(services, request, period)
    };
    let export = action(services, &class, "export", vec![], export);
    Class::new(&class).with_method(report).with_method(export)
}

/// The report as a page.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
) -> Result<Response, Throwable> {
    let template = match period {
        Period::Week | Period::Month => "reporting/report_by_user.html.twig",
        Period::Year => "reporting/report_by_user_year.html.twig",
    };
    let parameters = parameters(services, request, period, false)?;
    render(services, request, template, parameters)
}

/// `export()`: the report as an XLSX file.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
) -> Result<Response, Throwable> {
    let template = match period {
        Period::Week | Period::Month => "reporting/report_by_user_data.html.twig",
        Period::Year => "reporting/report_by_user_year_export.html.twig",
    };
    let parameters = parameters(services, request, period, true)?;
    let name = format!("user-{}ly", period.name().to_lowercase());
    template_file(services, request, template, parameters, &name)
}

/// `getData($request, $export)`.
fn parameters(
    services: &Arc<Services>,
    request: &RequestHandle,
    period: Period,
    is_export: bool,
) -> Result<PhpArray, Throwable> {
    deny_access_unless_granted(services, "report:user")?;
    let current = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let can_select_user = services.is_granted("view_other_timesheet")?
        && services.is_granted("view_other_reporting")?;
    let entity = Value::Object(find(services, USER, current.id())?);
    let values = Values::new(period.first(&dates).map_err(throwable)?, entity);
    let options = php_array!["include_user" => can_select_user];
    let form = sent_form(services, request, period.user_form(), &values, options)?;
    let profile = Profile::of(services, &values.get("user"))?;
    let range = period
        .range(&dates, &values.get("date"))
        .map_err(throwable)?;

    let user = (profile.user.id(), profile.value.clone());
    let query = StatisticQuery {
        unit: period.unit(),
        begin: &range.begin,
        end: &range.end,
        users: &[user],
        project: None,
        viewer: &services.viewer(&current)?,
    };
    let rows = rows(&services.database, &query).map_err(throwable)?;
    let columns = Statistic::new(
        period.unit(),
        &range.begin,
        &range.end,
        profile.value.clone(),
    );
    let view = form.create_view(None).map_err(throwable)?;
    let name = period.name().to_lowercase();
    Ok(php_array![
        "decimal" => is_export,
        "dataType" => values.get("sumType"),
        "report_title" => format!("report_user_{name}"),
        "box_id" => format!("user-{name}-reporting-box"),
        "form" => view_object(&view),
        "period" => Value::from(columns.map_err(throwable)?),
        "rows" => rows,
        "user" => profile.value,
        "begin" => DateTime::object(range.begin),
        "end" => DateTime::object(range.end),
        "export_route" => format!("report_user_{name}_export"),
    ])
}
