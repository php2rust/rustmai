//! `src/API/TimesheetController.php`: the time records in the API.
//!
//! Not ported: the route that changes an own field.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::extension::core::types::date_time_type;
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::timesheet_form::{find, granted_record};
use super::{action, deny_access_unless_granted, locale};
use crate::api::entity::{self, Rates, expanded_timesheet};
use crate::api::error::ValidationFailed;
use crate::api::parameters::{Parameters, Rule};
use crate::api::{add_pages, form_errors, no_content, response};
use crate::constants::MAX_PAGE_SIZE;
use crate::date_time_factory::{DateTimeFactory, utc_date};
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, USER};
use crate::error::throwable;
use crate::form::timesheet::TIMESHEET_API_EDIT_FORM;
use crate::repository::query::{BaseQuery, DEFAULT_PAGE_SIZE, Order, State, TimesheetQuery};
use crate::repository::tag;
use crate::repository::timesheet::{self, active_entries, find_by_ids, recent_activity_ids};
use crate::search_term::SearchTerm;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::timesheet::record::Timesheet;
use crate::timesheet::service::{Error, TimesheetService};
use crate::twig::translator::RequestTranslator;
use crate::user::User;

const CLASS: &str = "App\\API\\TimesheetController";
/// `RECENT_ACTIVITIES_MAX_SIZE`.
const MAX_RECENT: i64 = 100;
/// The number of recent records without a parameter.
const DEFAULT_RECENT: i64 = 10;

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id = || vec![Parameter::new("id")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "getAction", id(), get))
        .with_method(action(services, CLASS, "cgetAction", vec![], list))
        .with_method(action(services, CLASS, "postAction", vec![], create))
        .with_method(action(services, CLASS, "patchAction", id(), change))
        .with_method(action(services, CLASS, "recentAction", vec![], recent))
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
    let record = granted_record(services, arguments, None, attribute)?;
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
    response(&entity::timesheet(record, rates).map_err(throwable)?)
}

/// `renderCollection($timesheets, $groups)`: the records as `write` gives them.
fn render_list(
    services: &Services,
    records: Vec<Object>,
    write: fn(&Timesheet, Rates) -> Result<Value, Thrown>,
) -> Result<Response, Throwable> {
    let mut answer = Vec::new();
    for entity in records {
        let record = Timesheet::from_object(entity);
        let rates = rates(services, &record, Rates::Totals)?;
        answer.push(write(&record, rates).map_err(throwable)?);
    }
    response(&Value::Array(PhpArray::list(answer)))
}

/// The records with all their details, as other controllers of the API give
/// them.
pub(super) fn render_expanded(
    services: &Services,
    records: impl IntoIterator<Item = Timesheet>,
) -> Result<Response, Throwable> {
    let records = records.into_iter().map(|record| record.object().clone());
    render_list(services, records.collect(), expanded_timesheet)
}

/// The entities with these ids, if the user has access to them. Kimai ignores
/// an id that does not exist.
fn accessible(services: &Services, class: &str, ids: &[i64]) -> Result<Vec<i64>, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let mut known = Vec::new();
    for id in ids {
        let entity = run_now(manager.find(class, Value::Int(*id))).map_err(throwable)?;
        let Some(entity) = entity else {
            continue;
        };
        let is_granted = if class == USER {
            let user = User::from_entity(&entity).map_err(throwable)?;
            services.is_granted_on("access_user", &Value::new_object(user))?
        } else {
            services.is_granted_on("access", &Value::Object(entity))?
        };
        if !is_granted {
            let name = class.rsplit('\\').next().unwrap_or(class);
            return Err(denied(format!("Cannot access {name}: {id}")));
        }
        known.push(*id);
    }
    Ok(known)
}

/// The users whose records a client wants; none for the records of all users
/// that the user can see.
fn users_of(
    services: &Services,
    parameters: &Parameters,
    user: &User,
) -> Result<Vec<i64>, Throwable> {
    let one = parameters.filled("user", Rule::DigitsOr("all"))?;
    let many = parameters.list("users", Rule::Digits)?;
    if !services.is_granted("view_other_timesheet")? {
        return Ok(vec![user.id()]);
    }
    if one.as_deref() == Some("all") {
        return Ok(Vec::new());
    }
    let ids = Parameters::ids_of(many.iter().chain(&one));
    let users = accessible(services, USER, &ids)?;
    Ok(if users.is_empty() {
        vec![user.id()]
    } else {
        users
    })
}

/// The page, the order and the search of a list (`prepareQuery()`).
fn base_query(parameters: &Parameters, query: &mut BaseQuery) -> Result<(), Throwable> {
    if let Some(page) = parameters.number("page")?.filter(|page| *page > 0) {
        query.page = page;
    }
    if let Some(size) = parameters.number("size")? {
        query.page_size = if size < 1 {
            DEFAULT_PAGE_SIZE
        } else {
            size.min(MAX_PAGE_SIZE)
        };
    }
    match parameters.filled("order", Rule::OneOf(&["ASC", "DESC"]))? {
        Some(order) if order.starts_with("ASC") => query.order = Order::Ascending,
        Some(_) => query.order = Order::Descending,
        None => {}
    }
    let columns = Rule::OneOf(&["id", "begin", "end", "rate"]);
    if let Some(column) = parameters.filled("orderBy", columns)? {
        column.trim_end().clone_into(&mut query.order_by);
    }
    let term = parameters.filled("term", Rule::Any)?;
    query.search_term = term.as_deref().map(SearchTerm::new);
    Ok(())
}

/// The records that a client wants.
fn query_of(services: &Services, parameters: &Parameters) -> Result<TimesheetQuery, Throwable> {
    let user = current_user(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let mut query = TimesheetQuery::new(Some(services.viewer(&user)?));
    base_query(parameters, &mut query.base)?;

    // All parameters must be valid before the access to the entities matters.
    let customers = parameters.ids("customer", "customers")?;
    let projects = parameters.ids("project", "projects")?;
    let activities = parameters.ids("activity", "activities")?;
    let tags = parameters.list("tags", Rule::Any)?;
    let date = |name| {
        let text = parameters.filled(name, Rule::DateTime)?;
        let date = text.map(|text| dates.date(&text));
        date.transpose().map_err(throwable)
    };
    query.begin = date("begin")?;
    query.end = date("end")?;
    let modified_after = parameters.text("modified_after", Rule::DateTime)?;
    let modified_after = modified_after.map(|text| utc_date(&text));
    query.modified_after = modified_after.transpose().map_err(throwable)?;
    query.is_exported = parameters.flag("exported")?;
    query.is_billable = parameters.flag("billable")?;
    let state = parameters.flag("active")?;
    query.state = state.map(|is_running| {
        if is_running {
            State::Running
        } else {
            State::Stopped
        }
    });

    query.users = users_of(services, parameters, &user)?;
    query.customers = accessible(services, CUSTOMER, &customers)?;
    query.projects = accessible(services, PROJECT, &projects)?;
    query.activities = accessible(services, ACTIVITY, &activities)?;
    if !tags.is_empty() {
        query.tags = tag::visible_ids(&services.database, &tags).map_err(throwable)?;
        if query.tags.is_empty() {
            let arguments = HttpArgs::message("Given tags were not found");
            return Err(HttpException::bad_request(arguments).throwable());
        }
    }
    Ok(query)
}

/// `cgetAction()`: a page of the list.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    if !services.is_granted("view_own_timesheet")? {
        deny_access_unless_granted(services, "view_other_timesheet")?;
    }
    let parameters = Parameters::of_query(request);
    let full = Rule::OneOf(&["0", "1", "true", "false"]);
    let full = parameters.text("full", full)?;
    let query = query_of(services, &parameters)?;
    let result = timesheet::find(&services.database, &query).map_err(throwable)?;
    if result.pagination.page != query.base.page {
        // Pagerfanta has an exception for a page that does not exist.
        let arguments = HttpArgs::message("The page does not exist.");
        return Err(HttpException::not_found(arguments).throwable());
    }
    let is_full = full.is_some_and(|full| ["1", "true"].contains(&full.as_str()));
    let write = if is_full {
        expanded_timesheet
    } else {
        entity::timesheet
    };
    let mut response = render_list(services, result.records, write)?;
    add_pages(&mut response, &result.pagination)?;
    Ok(response)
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
    let records = active_entries(manager, user.id()).map_err(throwable)?;
    render_list(services, records, expanded_timesheet)
}

/// `recentAction($paramFetcher)`: the newest record of the user for each
/// project and activity.
fn recent(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let user = current_user(services)?;
    let parameters = Parameters::of_query(request);
    let size = parameters.number("size")?.unwrap_or(DEFAULT_RECENT);
    let begin = parameters.text("begin", Rule::DateTime)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let begin = begin.map(|begin| dates.date(&begin));
    let begin = begin.transpose().map_err(throwable)?;

    let viewer = services.viewer(&user)?;
    let database = &services.database;
    let size = size.min(MAX_RECENT);
    let ids = recent_activity_ids(database, user.id(), begin.as_ref(), size, &viewer);
    let records = find_by_ids(database, &viewer, &ids.map_err(throwable)?);
    render_list(services, records.map_err(throwable)?, expanded_timesheet)
}

/// `new TimesheetApiEditForm()` for a record, with the data of the request. It
/// has the fields for which the user has a permission.
fn submitted_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    record: &Timesheet,
    includes_user: bool,
) -> Result<FormRef, Throwable> {
    let user = current_user(services)?;
    let value = record.value();
    let is_granted = |attribute| services.is_granted_on(attribute, &value);
    let can_set_times = can_set_times(services)?;
    let options = php_array![
        "include_rate" => is_granted("edit_rate")?,
        "include_exported" => is_granted("edit_export")?,
        "include_billable" => is_granted("edit_billable")?,
        "include_user" => includes_user,
        "allow_begin_datetime" => can_set_times,
        "allow_end_datetime" => can_set_times,
        "date_format" => date_time_type::HTML5_FORMAT,
    ];
    let factory = services.form_factory(request, &user)?;
    let form = factory.create(TIMESHEET_API_EDIT_FORM, value.clone(), options);
    let form = form.map_err(throwable)?;
    let data = request.with(|request| request.request().all().clone());
    form.submit(Value::Array(data), false).map_err(throwable)?;
    Ok(form)
}

/// The answer with the errors of a form.
fn render_errors(form: &FormRef, request: &RequestHandle) -> Result<Response, Throwable> {
    form_errors(form, &RequestTranslator::new(locale(request)))
}

/// `postAction($request, $paramFetcher)`: a new record.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "create_own_timesheet")?;
    let user = current_user(services)?;
    let service = services.timesheet_service(request, &user)?;
    let record = Timesheet::new(&find(services, USER, user.id())?).map_err(throwable)?;
    let parameters = request.with(|request| request.query().all().clone());
    service.prepare(&record, &parameters).map_err(throwable)?;

    let includes_user = services.is_granted("create_other_timesheet")?;
    let form = submitted_form(services, request, &record, includes_user)?;
    if !form.is_valid().map_err(throwable)? {
        return render_errors(&form, request);
    }
    match service.save(&record) {
        Ok(()) if Parameters::of_query(request).has("full") => {
            let rates = rates(services, &record, Rates::All)?;
            response(&expanded_timesheet(&record, rates).map_err(throwable)?)
        }
        Ok(()) => render(services, &record),
        Err(error @ (Error::Invalid(_) | Error::CannotStop(_))) => {
            let error = FormError::message(error.message());
            form.add_error(error).map_err(throwable)?;
            render_errors(&form, request)
        }
        Err(error) => Err(exception(error)),
    }
}

/// `patchAction($request, $timesheet)`: changes the properties that the
/// request has.
fn change(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let record = record(services, arguments, "edit")?;
    let includes_user = services.is_granted("edit_other_timesheet")?;
    let form = submitted_form(services, request, &record, includes_user)?;
    if !form.is_valid().map_err(throwable)? {
        return render_errors(&form, request);
    }
    let saved = service(services, request)?.save(&record);
    saved.map_err(exception)?;
    render(services, &record)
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
    let parameters = Parameters::of_body(request);
    let copies_details = parameters.filled("copy", Rule::OneOf(&["all"]))?.is_some();
    let begin = parameters.text("begin", Rule::DateTime)?;
    let user = current_user(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    if begin.is_some() && !can_set_times(services)? {
        return Err(denied("Cannot set begin in the current tracking mode"));
    }
    let begin = dates.date(begin.as_deref().unwrap_or("now"));
    let begin = begin.map_err(throwable)?;

    let copy = Timesheet::new(&find(services, USER, user.id())?).map_err(throwable)?;
    copy.set_begin(&begin).map_err(throwable)?;
    copy.copy_work(&original).map_err(throwable)?;
    if copies_details {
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
