//! `src/API/TimesheetController.php`: the time records in the API.
//!
//! Not ported: the list, the recent records, and the routes that create or
//! change a record or an own field.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::timesheet_form::{find, granted_record};
use super::{action, deny_access_unless_granted};
use crate::api::entity::{Rates, expanded_timesheet, timesheet};
use crate::api::error::ValidationFailed;
use crate::api::{no_content, response};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::repository::timesheet::active_entries;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::timesheet::record::Timesheet;
use crate::timesheet::service::{Error, TimesheetService};
use crate::user::User;

const CLASS: &str = "App\\API\\TimesheetController";
/// `BaseApiController::DATE_FORMAT_PHP`.
const DATE_FORMAT: &str = "Y-m-d\\TH:i:s";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id = || vec![Parameter::new("id")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "getAction", id(), get))
        .with_method(action(services, CLASS, "activeAction", vec![], active))
        .with_method(action(services, CLASS, "stopAction", id(), stop))
        .with_method(action(services, CLASS, "restartAction", id(), restart))
        .with_method(action(services, CLASS, "duplicateAction", id(), duplicate))
        .with_method(action(services, CLASS, "exportAction", id(), export))
        .with_method(action(services, CLASS, "deleteAction", id(), delete))
}

fn current_user(services: &Services) -> Result<User, Throwable> {
    let user = services.current_user()?;
    user.ok_or_else(|| denied("Need a user for API access"))
}

fn denied(message: impl Into<String>) -> Throwable {
    throwable(SecurityError::access_denied(message))
}

/// The record of the argument `id`, if the user has the permission for it.
fn record(
    services: &Services,
    arguments: &[Value],
    attribute: &str,
) -> Result<Timesheet, Throwable> {
    let record = granted_record(services, arguments, attribute)?;
    deny_access_unless_granted(services, "API")?;
    Ok(record)
}

fn service(services: &Services, request: &RequestHandle) -> Result<TimesheetService, Throwable> {
    services.timesheet_service(request, &current_user(services)?)
}

/// An error of the service as the exception that PHP throws.
fn exception(error: Error) -> Throwable {
    let message = error.message();
    match error {
        Error::Invalid(violations) | Error::CannotStop(violations) => throwable(ValidationFailed {
            message,
            violations,
        }),
        Error::Denied(_) => denied(message),
        Error::Other(thrown) => throwable(thrown),
    }
}

/// `RateExclusionStrategy`: who has no permission for the rates of a record
/// gets no rates.
fn rates(services: &Services, record: &Timesheet, visible: Rates) -> Result<Rates, Throwable> {
    let is_visible = services.is_granted_on("view_rate", &record.value())?;
    Ok(if is_visible { visible } else { Rates::Hidden })
}

/// `renderEntity($timesheet, self::GROUPS_ENTITY)`.
fn render(services: &Services, record: &Timesheet) -> Result<Response, Throwable> {
    let rates = rates(services, record, Rates::All)?;
    response(&timesheet(record, rates).map_err(throwable)?)
}

/// `getAction($timesheet)`.
fn get(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    render(services, &record(services, arguments, "view")?)
}

/// `activeAction()`: the records of the user that run.
fn active(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let user = current_user(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let mut answer = Vec::new();
    for entity in active_entries(manager, user.id()).map_err(throwable)? {
        let record = Timesheet::from_object(entity);
        let rates = rates(services, &record, Rates::Totals)?;
        answer.push(expanded_timesheet(&record, rates).map_err(throwable)?);
    }
    response(&Value::Array(PhpArray::list(answer)))
}

/// `stopAction($timesheet)`.
fn stop(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let record = record(services, arguments, "stop")?;
    service(services, request)?
        .stop(&record)
        .map_err(exception)?;
    render(services, &record)
}

/// What the body of a request to start a record again has.
struct RestartParameters {
    /// `copy`: the new record gets also the details of the old one.
    copies_details: bool,
    /// `begin`: the begin of the new record, if it is not now.
    begin: Option<String>,
}

fn is_date(text: &str) -> bool {
    DateTimeImmutable::create_from_format_with_errors(DATE_FORMAT, text, None)
        .is_ok_and(|(_, errors)| errors.warning_count == 0)
}

impl RestartParameters {
    /// `ParamFetcher`: a value that breaks a rule is an error.
    fn of(request: &RequestHandle) -> Result<Self, Throwable> {
        let parameters = request.with(|request| request.request().all().clone());
        let refuse = |name: &str| {
            let text = format!("Parameter \"{name}\" of value is not valid.");
            HttpException::bad_request(HttpArgs::message(text)).throwable()
        };
        let text = |name: &str| match parameters.get(&name.into()) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.to_string_lossy().into_owned())),
            Some(_) => Err(refuse(name)),
        };
        let copy = text("copy")?;
        // `RegexValidator` and `DateTimeValidator` accept an empty text.
        let copy = copy.filter(|copy| !copy.is_empty());
        if copy.as_deref().is_some_and(|copy| copy != "all") {
            return Err(refuse("copy"));
        }
        let begin = text("begin")?;
        if begin
            .as_deref()
            .is_some_and(|begin| !begin.is_empty() && !is_date(begin))
        {
            return Err(refuse("begin"));
        }
        Ok(Self {
            copies_details: copy.is_some(),
            begin,
        })
    }
}

/// `canUpdateTimesWithAPI()` of the active tracking mode.
fn can_set_times(services: &Services) -> Result<bool, Throwable> {
    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    Ok(mode == TrackingMode::Default || services.is_granted("edit_other_timesheet")?)
}

/// `restartAction($timesheet, $paramFetcher)`: a new record of the user with
/// the same project and activity.
fn restart(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let original = record(services, arguments, "start")?;
    let parameters = RestartParameters::of(request)?;
    let user = current_user(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    if parameters.begin.is_some() && !can_set_times(services)? {
        return Err(denied("Cannot set begin in the current tracking mode"));
    }
    let begin = dates.date(parameters.begin.as_deref().unwrap_or("now"));
    let begin = begin.map_err(throwable)?;

    let copy = Timesheet::new(&find(services, USER, user.id())?).map_err(throwable)?;
    copy.set_begin(&begin).map_err(throwable)?;
    copy.copy_work(&original).map_err(throwable)?;
    if parameters.copies_details {
        copy.copy_details(&original).map_err(throwable)?;
    }
    let service = services.timesheet_service(request, &user)?;
    service
        .prepare(&copy, &PhpArray::new())
        .map_err(throwable)?;
    service.save(&copy).map_err(exception)?;
    render(services, &copy)
}

/// `duplicateAction($timesheet)`.
fn duplicate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let original = record(services, arguments, "duplicate")?;
    let copy = original.duplicate().map_err(throwable)?;
    service(services, request)?.save(&copy).map_err(exception)?;
    render(services, &copy)
}

/// `exportAction($timesheet)`: changes the mark for exported records.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let record = record(services, arguments, "edit_export")?;
    let is_exported = record.is_exported().map_err(throwable)?;
    if is_exported && !services.is_granted("edit_exported_timesheet")? {
        return Err(denied("User cannot edit an exported timesheet"));
    }
    record.set_exported(!is_exported).map_err(throwable)?;
    service(services, request)?
        .save(&record)
        .map_err(exception)?;
    render(services, &record)
}

/// `deleteAction($timesheet)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let record = record(services, arguments, "delete")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let deleted = service(services, request)?.delete(&record);
    deleted.map_err(throwable)?;
    no_content()
}
