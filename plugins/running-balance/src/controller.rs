//! `Controller/RunningBalanceController.php`.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::balance::{Balance, Budgeted};
use crate::form::REPORT_FORM;

const CLASS: &str = "KimaiPlugin\\RunningBalanceBundle\\Controller\\RunningBalanceController";
pub(crate) const PERMISSION: &str = "view_reporting";
/// `timeResolution`: each month or each day.
const MONTHLY: Value = Value::Int(0);
const DAILY: Value = Value::Int(1);

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "report", vec![], report))
}

/// The balance of the selected project.
fn balance(
    services: &Services,
    dates: &DateTimeFactory,
    project: &Value,
    steps: &Value,
) -> Result<Balance, Thrown> {
    let project = project.as_object().map(Budgeted::of);
    let Some(project) = project.transpose()?.flatten() else {
        return Ok(Balance::default());
    };
    if *steps == MONTHLY {
        project.by_month(&services.database, dates)
    } else {
        // Without a selection, the PHP plugin counts the days but no records.
        project.by_day(&services.database, dates, *steps == DAILY)
    }
}

/// `report($request, …)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let values = StdClass::object(php_array!["project" => Value::Null, "timeResolution" => 0]);
    let factory = services.form_factory(request, &user)?;
    let form = factory.create_named("", REPORT_FORM, values.clone(), PhpArray::new());
    let form = form.map_err(throwable)?;
    let query = request.with(|request| request.query().all().clone());
    form.submit(query.into(), true).map_err(throwable)?;

    let value = |name: &str| {
        let values = values.as_object().map(|values| values.properties());
        let value = values.and_then(|values| values.get(&Key::from(name)).cloned());
        value.unwrap_or_default()
    };
    let (project, steps) = (value("project"), value("timeResolution"));
    let balance = balance(services, &dates, &project, &steps).map_err(throwable)?;
    let form = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "report_title" => "Running Balance report",
        "form" => view_object(&form),
        "project" => project,
        "timeResolution" => steps,
        "days_in_month" => balance.days_in_month(),
        "years" => balance.years(),
        "running_duration_balance" => balance.values(),
    ];
    render(
        services,
        request,
        "@RunningBalance/report.html.twig",
        parameters,
    )
}
