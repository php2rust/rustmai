//! `src/Controller/Reporting/CustomerMonthlyProjectsController.php`: the work
//! in the projects of the customers in a month.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::super::entity_pages::signed_in;
use super::super::{action, deny_access_unless_granted, render};
use super::{Period, Range, Values, month_file, sent_form, translations};
use crate::date_time_factory::{DateTimeFactory, modify};
use crate::doctrine::entity::{id, text};
use crate::error::throwable;
use crate::export::project_report::{SumType, customer_file};
use crate::form::project_reporting::CUSTOMER_PROJECTS_FORM;
use crate::reporting::customer_projects::CustomerReport;
use crate::repository::project_report::CustomerQuery;
use crate::repository::user::find_for_report;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\Reporting\\CustomerMonthlyProjectsController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], show))
        .with_method(action(services, CLASS, "export", vec![], export))
}

struct Data {
    /// The form, as a view.
    form: Value,
    sum_type: String,
    month: Range,
    report: CustomerReport,
}

/// `getData($request, $repository, $userRepository)`.
fn data(services: &Arc<Services>, request: &RequestHandle) -> Result<Data, Throwable> {
    deny_access_unless_granted(services, "report:customer")?;
    deny_access_unless_granted(services, "report:other")?;
    let user = signed_in(services)?;
    let viewer = services.viewer(&user)?;
    let database = &services.database;
    let manager = database.manager().map_err(throwable)?;
    let users = find_for_report(manager, &viewer, None).map_err(throwable)?;
    let users: Result<Vec<_>, _> = users.iter().map(id).collect();

    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let first = Period::Month.first(&dates).map_err(throwable)?;
    let values = Values::of(php_array![
        "date" => DateTime::object(first),
        "customer" => Value::Null,
        "sumType" => "duration",
    ]);
    let form = sent_form(
        services,
        request,
        CUSTOMER_PROJECTS_FORM,
        &values,
        PhpArray::new(),
    )?;
    let date = if form.is_valid().map_err(throwable)? {
        // The form keeps the selected day, so only a copy can change.
        date_of(&values.get("date")).map_or(Value::Null, DateTime::object)
    } else {
        Value::Null
    };
    let month = Period::Month.range(&dates, &date).map_err(throwable)?;
    let customer = values.get("customer");
    let customer = customer.as_object().map(id).transpose();
    let query = CustomerQuery {
        begin: &month.begin,
        end: &month.end,
        users: &users.map_err(throwable)?,
        customer: customer.map_err(throwable)?,
        viewer: &viewer,
    };
    let report = CustomerReport::load(database, &query).map_err(throwable)?;
    let form = form.create_view(None).map_err(throwable)?;
    Ok(Data {
        form: view_object(&form),
        sum_type: text(&values.get("sumType")).unwrap_or_else(|| "duration".to_owned()),
        month,
        report,
    })
}

/// `report()`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let data = data(services, request)?;
    let month = data.month.begin;
    let other = |modifier| {
        let month = modify(&month, modifier).map(DateTime::object);
        month.map_err(throwable)
    };
    let parameters = php_array![
        "dataType" => data.sum_type,
        "report_title" => "report_customer_monthly_projects",
        "export_route" => "report_customer_monthly_projects_export",
        "form" => data.form,
        "next" => other("+1 month")?,
        "previous" => other("-1 month")?,
        "current" => DateTime::object(month),
        "decimal" => false,
        "stats" => data.report.value(),
    ];
    render(
        services,
        request,
        "reporting/customer/monthly_projects.html.twig",
        parameters,
    )
}

/// `export()`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let data = data(services, request)?;
    let texts = [
        "customer",
        "project",
        "user",
        "duration",
        "revenue",
        "costs",
        "sum.total",
    ];
    let texts = translations(request, &texts)?;
    let translate = |text: &str| texts.get(text).cloned().unwrap_or_default();
    let content = customer_file(&data.report, SumType::new(&data.sum_type), translate);
    let content = content.map_err(throwable)?;
    month_file(content, "users-monthly", &data.month.begin)
}
