//! `Controller/PeriodInsertController.php` and
//! `Repository/PeriodInsertRepository.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::{UPDATE_SUCCESS, add_violations, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, redirect_to_route, render, signed_in, url,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::{Error, TimesheetService};
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::form::{FIRST_FORM, PERIOD_FORM};
use crate::period::Period;

const CLASS: &str = "KimaiPlugin\\PeriodInsertBundle\\Controller\\PeriodInsertController";
/// The route, which has the same name as the permission.
pub(crate) const ROUTE: &str = "period_insert";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let index = action(services, CLASS, "indexAction", vec![], index);
    Class::new(CLASS).with_method(index)
}

/// `savePeriodInsert($periodInsert)`: the records are stored when all of them
/// are valid.
fn save(service: &TimesheetService, period: &Period) -> Result<(), Error> {
    let mut records = Vec::new();
    for date in period.valid_dates()? {
        let record = period.record_at(&date)?;
        service.validate(&record)?;
        records.push(record);
    }
    records.iter().try_for_each(|record| service.save(record))
}

/// `getInsertForm($periodInsert, $timesheet)`: the options of the form.
fn options(
    services: &Arc<Services>,
    record: &Timesheet,
    mode: TrackingMode,
) -> Result<PhpArray, Throwable> {
    let is_granted = |attribute| services.is_granted_on(attribute, &record.value());
    Ok(php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        "include_user" => services.is_granted("create_other_timesheet")?,
        "include_rate" => is_granted("edit_rate")?,
        "include_billable" => is_granted("edit_billable")?,
        "include_exported" => is_granted("edit_export")?,
        "allow_begin_datetime" => mode.can_edit_begin(),
        "duration_minutes" => services.configuration.duration_increment_minutes(),
        "timezone" => signed_in(services)?.timezone(),
    ])
}

/// The error as an answer of the server.
fn answer(error: Error) -> Throwable {
    match error {
        Error::Denied(message) => {
            throwable(HttpException::access_denied(HttpArgs::message(message)))
        }
        Error::Other(thrown) => throwable(thrown),
        error => throwable(Thrown::new("LogicException", error.message(), 0)),
    }
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ROUTE)?;
    let user = signed_in(services)?;
    let service = services.timesheet_service(request, &user)?;
    let factory = services.form_factory(request, &user)?;
    let owner = load(&services.database, &user).map_err(throwable)?;
    let owner = owner.ok_or_else(|| {
        throwable(HttpException::not_found(HttpArgs::message(
            "The user does not exist.",
        )))
    })?;

    let parameters = request.with(|request| request.query().all().clone());
    let record = Timesheet::new(&owner).map_err(throwable)?;
    service.prepare(&record, &parameters).map_err(throwable)?;
    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    let options = options(services, &record, mode)?;
    let period = Period::new(&record).map_err(throwable)?;
    if !mode.can_edit_begin() {
        let begin = record.begin().map_err(throwable)?;
        period.set_begin_time(begin).map_err(throwable)?;
    }

    // A link can have values for the form.
    let with_user = php_array!["include_user" => services.is_granted("create_other_timesheet")?];
    let first = factory.create_named("", FIRST_FORM, period.value(), with_user);
    let first = first.map_err(throwable)?;
    first
        .submit(Value::Array(parameters), false)
        .map_err(throwable)?;

    let form = factory.create(PERIOD_FORM, period.value(), options);
    let form = form.map_err(throwable)?;
    if is_sent(request, &form)? {
        match save(&service, &period) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(Error::Invalid(violations)) => add_violations(&form, &violations)?,
            Err(error) => return Err(answer(error)),
        }
    }
    let help = "https://www.kimai.org/store/lnngyn-period-insert-bundle.html";
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("periodinsert").with_help(help).value(),
        "route_back" => "timesheet",
        "form" => view_object(&view),
    ];
    render(
        services,
        request,
        "@PeriodInsert/index.html.twig",
        parameters,
    )
}
