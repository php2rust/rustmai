//! `API/PlannedActivityController.php` and `API/PublicHolidayController.php`.

use std::sync::Arc;

use kimai_rs::api::entity::{part, safe_color};
use kimai_rs::api::parameters::{Parameters, Rule};
use kimai_rs::api::{no_content, response};
use kimai_rs::controller::api_form::refusal;
use kimai_rs::controller::{
    Body, access_denied, action, deny_access_unless_granted, deny_access_unless_granted_on, find,
    locale, signed_in,
};
use kimai_rs::doctrine::entity::{id, read, read_text, related, write};
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::Source;
use crate::entity::{
    PLANNED_ACTIVITY, date, dates, days_between, is_on, is_recurring, midnight, name_of,
    new_activity,
};
use crate::form::{ACTIVITY_API_FORM, INCLUDE_RECURRENCE, INCLUDE_RESERVATION, INCLUDE_USER};
use crate::holidays::HolidayProvider;
use crate::repository::{
    self, Filter, by_filter, confirm, find as find_entity, repeat,
    reservations as all_reservations, update_future,
};
use crate::service::{prepare_confirmation, visible_users};
use crate::voter::{CREATE, DELETE, EDIT, VIEW};

const ACTIVITIES: &str = "KimaiPlugin\\PlannerBundle\\API\\PlannedActivityController";
const HOLIDAYS: &str = "KimaiPlugin\\PlannerBundle\\API\\PublicHolidayController";
/// `PublicHolidayController::MAX_DAYS`.
const MAX_DAYS: i64 = 366;

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let method =
        |name, parameters, body: Body| action(services, ACTIVITIES, name, parameters, body);
    let id = || vec![Parameter::new("id").typed("int")];
    [
        Class::new(ACTIVITIES)
            .with_method(method("cgetAction", vec![], list))
            .with_method(method("confirmTentativeAction", vec![], confirm_tentative))
            .with_method(method("getAction", id(), get))
            .with_method(method("postAction", vec![], create))
            .with_method(method("patchAction", id(), change))
            .with_method(method("deleteAction", id(), delete)),
        Class::new(HOLIDAYS).with_method(action(
            services,
            HOLIDAYS,
            "cgetAction",
            vec![],
            list_holidays,
        )),
    ]
}

fn check(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "view_planner")
}

fn bad_request(message: impl Into<String>) -> Throwable {
    HttpException::bad_request(HttpArgs::message(message.into())).throwable()
}

/// The activity of the address, if the user has the right for it. PHP finds
/// it before it checks a right.
fn activity(
    services: &Services,
    arguments: &[Value],
    attribute: &str,
) -> Result<Object, Throwable> {
    let activity = find(
        services,
        PLANNED_ACTIVITY,
        arguments.get(1).map_or(0, to_int),
    )?;
    check(services)?;
    deny_access_unless_granted_on(services, attribute, &Value::Object(activity.clone()))?;
    Ok(activity)
}

/// A reservation as the serializer writes it.
fn reservation_data(reservation: &Object) -> Result<Value, Thrown> {
    let name = read_text(reservation, "name")?;
    let data = php_array![
        "color-safe" => safe_color(reservation, &name)?,
        "id" => read(reservation, "id")?,
        "name" => name,
        "archived" => read(reservation, "archived")?,
        "color" => read(reservation, "color")?,
    ];
    Ok(data.into())
}

/// An activity as the serializer writes it.
fn activity_data(activity: &Object) -> Result<Value, Thrown> {
    let value = |name| read(activity, name);
    let day = |name| {
        let day = date(activity, name)?;
        Ok::<_, Thrown>(day.map_or(Value::Null, |day| day.format("Y-m-d\\TH:i:sO").into()))
    };
    let reservation = related(activity, "reservation")?;
    let reservation = reservation.as_ref().map(reservation_data).transpose()?;
    let data = php_array![
        "name" => name_of(activity)?.map_or(Value::Null, Value::from),
        "id" => value("id")?,
        "user" => part(related(activity, "user")?)?,
        "begin" => day("begin")?,
        "end" => day("end")?,
        "customer" => part(related(activity, "customer")?)?,
        "project" => part(related(activity, "project")?)?,
        "hoursPerDay" => value("hoursPerDay")?,
        "timeOff" => is_on(activity, "timeOff")?,
        "comment" => value("comment")?,
        "recurrenceGroup" => value("recurrenceGroup")?,
        "tentative" => value("tentative")?,
        "reservation" => reservation.unwrap_or_default(),
        "color" => value("color")?,
    ];
    Ok(data.into())
}

fn render(activity: &Object) -> Result<Response, Throwable> {
    response(&activity_data(activity).map_err(throwable)?)
}

/// The entities of a list parameter that the user can see.
fn accessible(
    services: &Services,
    parameters: &Parameters,
    [name, class, label]: [&str; 3],
) -> Result<Vec<i64>, Throwable> {
    let ids = Parameters::ids_of(&parameters.list(name, Rule::Digits)?);
    let manager = services.database.manager().map_err(throwable)?;
    let mut found = Vec::new();
    for entity in find_by_ids(manager, class, &ids, &[]).map_err(throwable)? {
        let id = id(&entity).map_err(throwable)?;
        check_access(services, entity, label, id)?;
        found.push(id);
    }
    Ok(found)
}

fn check_access(
    services: &Services,
    entity: Object,
    label: &str,
    id: i64,
) -> Result<(), Throwable> {
    if services.is_granted_on("access", &Value::Object(entity))? {
        return Ok(());
    }
    Err(access_denied(&format!("Cannot access {label}: {id}")))
}

/// `cgetAction()` of the activities.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let parameters = Parameters::of_query(request);
    let user = parameters.number("user")?;
    let begin = parameters.filled("begin", Rule::Date)?;
    let end = parameters.filled("end", Rule::Date)?;
    let tentative = parameters.flag("tentative")?;
    let mut reservations = Parameters::ids_of(&parameters.list("reservations", Rule::Digits)?);
    if !reservations.is_empty() {
        // Unknown reservations are no filter, as in PHP.
        let known = all_reservations(&services.database, true).map_err(throwable)?;
        let known: Result<Vec<_>, _> = known.iter().map(id).collect();
        let known = known.map_err(throwable)?;
        reservations.retain(|id| known.contains(id));
    }
    let mut users = Vec::new();
    for visible in visible_users(services, &signed_in(services)?, None)? {
        let id = id(&visible).map_err(throwable)?;
        if user.is_none_or(|user| user == id) {
            users.push(id);
        }
    }
    let filter = Filter {
        users,
        begin,
        end,
        customers: accessible(services, &parameters, ["customers", CUSTOMER, "Customer"])?,
        projects: accessible(services, &parameters, ["projects", PROJECT, "Project"])?,
        tentative,
        reservations,
    };
    let found = by_filter(&services.database, &filter).map_err(throwable)?;
    let found: Result<Vec<_>, _> = found.iter().map(activity_data).collect();
    response(&PhpArray::list(found.map_err(throwable)?).into())
}

/// `confirmTentativeAction()`.
fn confirm_tentative(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    deny_access_unless_granted(services, "edit_planner")?;
    let project = request.with(|request| request.request().get("project", Value::Null));
    let project = project.map_err(throwable)?;
    let is_number = project
        .to_php_string()
        .is_some_and(|project| is_numeric(project.as_bytes()));
    if !is_number {
        return Err(bad_request("Missing project"));
    }
    let project_id = to_int(&project);
    let project = find_entity(&services.database, PROJECT, project_id).map_err(throwable)?;
    let project = project.ok_or_else(|| {
        throwable(HttpException::not_found(HttpArgs::message(
            "Unknown project",
        )))
    })?;
    check_access(services, project, "Project", project_id)?;
    let confirmation = prepare_confirmation(services, project_id)?;
    confirm(&services.database, &confirmation.activities).map_err(throwable)?;
    let ids = |activities: &[Object]| {
        let ids = activities.iter().map(|activity| read(activity, "id"));
        let ids: Result<Vec<_>, _> = ids.collect();
        Ok::<_, Throwable>(PhpArray::list(ids.map_err(throwable)?))
    };
    let data = php_array![
        "confirmed" => ids(&confirmation.activities)?,
        "skipped" => ids(&confirmation.skipped)?,
    ];
    response(&data.into())
}

/// `getAction($activity)`.
fn get(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    render(&activity(services, arguments, VIEW)?)
}

/// The form with the data of the request.
fn submitted(
    services: &Arc<Services>,
    request: &RequestHandle,
    activity: &Object,
    data: PhpArray,
    repeats: bool,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        INCLUDE_USER => true,
        INCLUDE_RECURRENCE => repeats,
        INCLUDE_RESERVATION => services.is_granted("plan_reservations_planner")?,
    ];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(ACTIVITY_API_FORM, Value::Object(activity.clone()), options)
        .map_err(throwable)?;
    form.submit(Value::Array(data), false).map_err(throwable)?;
    Ok(form)
}

/// `assertAccess($attribute, $activity)`.
fn assert_access(services: &Services, attribute: &str, activity: &Object) -> Result<(), Throwable> {
    if services.is_granted_on(attribute, &Value::Object(activity.clone()))? {
        return Ok(());
    }
    Err(access_denied(&format!(
        "Not allowed to {attribute} planned activities for this user"
    )))
}

fn sent(request: &RequestHandle) -> PhpArray {
    request.with(|request| request.request().all().clone())
}

/// `postAction($request)`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    deny_access_unless_granted(services, "create_planner")?;
    let user = find(services, USER, signed_in(services)?.id())?;
    let activity = new_activity().map_err(throwable)?;
    write(&activity, "user", Value::Object(user)).map_err(throwable)?;
    let form = submitted(services, request, &activity, sent(request), true)?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    assert_access(services, CREATE, &activity)?;
    let database = &services.database;
    database.store(&activity).map_err(throwable)?;
    let weeks = form.get("recurrentWeeks").map_err(throwable)?;
    if let Value::Int(weeks) = weeks.get_data().map_err(throwable)? {
        repeat(database, &activity, weeks).map_err(throwable)?;
    }
    render(&activity)
}

/// The id of the user of an activity.
fn owner(activity: &Object) -> Result<Option<i64>, Throwable> {
    let user = related(activity, "user").map_err(throwable)?;
    user.as_ref().map(id).transpose().map_err(throwable)
}

/// `patchAction($request, $activity)`.
fn change(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments, EDIT)?;
    let mut data = sent(request);
    // Kimai changes the names of the fields, such as `edit_mode`.
    let modes = ["editMode", "edit_mode"].map(|name| data.remove(&Key::from(name)));
    let mode = modes.into_iter().flatten().find(|mode| !mode.is_null());
    let is_future = match mode {
        None => false,
        Some(mode) if mode == "single".into() => false,
        Some(mode) if mode == "future".into() => true,
        Some(_) => {
            return Err(bad_request(
                "Invalid edit_mode, allowed values: single, future",
            ));
        }
    };
    let previous_owner = owner(&activity)?;
    let previous = dates(&activity).map_err(throwable)?;
    let form = submitted(services, request, &activity, data, false)?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    if owner(&activity)? != previous_owner {
        assert_access(services, EDIT, &activity)?;
    }
    let database = &services.database;
    database.store(&activity).map_err(throwable)?;
    if is_future {
        update_future(database, &activity, previous.as_ref()).map_err(throwable)?;
    }
    render(&activity)
}

/// `deleteAction($request, $activity)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments, DELETE)?;
    let has_mode = request.with(|request| request.query().has("mode"));
    let mode = Source::Query.text(request, "mode")?;
    let is_future = match mode.as_str() {
        "single" => false,
        "future" => true,
        "" if !has_mode => false,
        _ => {
            return Err(bad_request("Invalid mode, allowed values: single, future"));
        }
    };
    let is_future = is_future && is_recurring(&activity).map_err(throwable)?;
    repository::delete(&services.database, &activity, is_future).map_err(throwable)?;
    no_content()
}

/// `cgetAction()` of the public holidays.
fn list_holidays(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let parameters = Parameters::of_query(request);
    let wanted = Parameters::ids_of(&parameters.list("users", Rule::Digits)?);
    let day = |name: &str| {
        let day = parameters.filled(name, Rule::Date)?.ok_or_else(|| {
            bad_request(format!(
                "The \"{name}\" parameter is required, format: Y-m-d"
            ))
        })?;
        midnight(&day).map_err(throwable)
    };
    let [begin, end] = [day("begin")?, day("end")?];
    if end < begin {
        return Err(bad_request("The end must not be before the begin"));
    }
    if days_between(&begin, &end).map_err(throwable)? + 1 > MAX_DAYS {
        let message = format!("The range must not be longer than {MAX_DAYS} days");
        return Err(bad_request(message));
    }
    let has_wanted = parameters.has("users") && !wanted.is_empty();
    let locale = locale(request);
    let mut provider = HolidayProvider::new(&services.configuration, &locale);
    let mut result = Vec::new();
    for entity in visible_users(services, &signed_in(services)?, None)? {
        let user = User::from_entity(&entity).map_err(throwable)?;
        if has_wanted && !wanted.contains(&user.id()) {
            continue;
        }
        let holidays = provider.holidays(&user, [&begin, &end]);
        for (date, holiday) in holidays.map_err(throwable)? {
            let data = php_array![
                "user" => user.id(),
                "date" => date,
                "name" => holiday.name.as_str(),
                "calendar" => holiday.calendar.as_str(),
                "calendarName" => holiday.calendar_name.as_str(),
                "type" => holiday.kind,
            ];
            result.push(data.into());
        }
    }
    response(&PhpArray::list(result).into())
}
