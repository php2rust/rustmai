//! The actions of `Controller/WeeklyPlannerController.php` for one activity.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    access_denied, deny_access_unless_granted, find, flash, locale, render, signed_in, url,
};
use kimai_rs::doctrine::entity::{id, read, related, text, write};
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::extension::core::types::{choice_type, form_type};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::validator::ValidatorInterface as _;

use super::weekly::PERMISSION;
use super::{
    DELETED, Source, TOKEN_ERROR, UPDATED, flash_success, has_token, is_token_valid, json,
    redirect_to_week,
};
use crate::entity::{
    DAY, PLANNED_ACTIVITY, RESERVATION, date, dates, is_on, is_recurring, midnight, new_activity,
    set_date, set_reservation, set_time_off,
};
use crate::form::{
    ACTIVITY_FORM, INCLUDE_RECURRENCE, INCLUDE_RECURRENCE_MODE, INCLUDE_RESERVATION, INCLUDE_USER,
    series_choice,
};
use crate::repository::{self, find as find_entity, overlaps, repeat, update_future};
use crate::voter::{CREATE, DELETE, EDIT};

/// The name of the token for the scripts of the table.
const MOVE_TOKEN: &str = "planner_move";
const BAD_REQUEST: i64 = 400;
const FORBIDDEN: i64 = 403;
const UNPROCESSABLE: i64 = 422;

/// The activity of the address. PHP finds it before it checks a right.
fn activity(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let activity = find(
        services,
        PLANNED_ACTIVITY,
        arguments.get(1).map_or(0, to_int),
    )?;
    deny_access_unless_granted(services, PERMISSION)?;
    Ok(activity)
}

fn is_granted(services: &Services, attribute: &str, entity: &Object) -> Result<bool, Throwable> {
    services.is_granted_on(attribute, &Value::Object(entity.clone()))
}

fn check(services: &Services, attribute: &str, entity: &Object) -> Result<(), Throwable> {
    if is_granted(services, attribute, entity)? {
        return Ok(());
    }
    Err(access_denied("Access Denied."))
}

/// An entity of the class with this id. 0 is no entity.
fn optional(services: &Services, class: &str, id: i64) -> Result<Option<Object>, Throwable> {
    if id <= 0 {
        return Ok(None);
    }
    find_entity(&services.database, class, id).map_err(throwable)
}

/// `findSelectableReservation($id)`.
fn selectable_reservation(services: &Services, id: i64) -> Result<Option<Object>, Throwable> {
    let Some(reservation) = optional(services, RESERVATION, id)? else {
        return Ok(None);
    };
    let is_archived = is_on(&reservation, "archived").map_err(throwable)?;
    Ok((!is_archived).then_some(reservation))
}

/// `prefillCustomerAndProject($activity, $request)`.
fn fill_in_work(
    services: &Services,
    request: &RequestHandle,
    activity: &Object,
) -> Result<(), Throwable> {
    let part = |class, name| {
        let entity = optional(services, class, Source::Query.number(request, name)?)?;
        Ok::<_, Throwable>(match entity {
            Some(entity) if is_granted(services, "access", &entity)? => Some(entity),
            _ => None,
        })
    };
    let mut customer = None;
    if let Some(project) = part(PROJECT, "project")? {
        customer = related(&project, "customer").map_err(throwable)?;
        write(activity, "project", Value::Object(project)).map_err(throwable)?;
    }
    if customer.is_none() {
        customer = part(CUSTOMER, "customer")?;
    }
    if let Some(customer) = customer {
        write(activity, "customer", Value::Object(customer)).map_err(throwable)?;
    }
    Ok(())
}

/// The days of a new activity from the address. Without them it is today.
fn fill_in_days(request: &RequestHandle, activity: &Object) -> Result<(), Throwable> {
    let day = |name| {
        let text = Source::Query.text(request, name)?;
        let text = Some(text).filter(|text| !text.is_empty());
        Ok::<_, Throwable>(text.and_then(|text| midnight(&text).ok()))
    };
    if let Some(begin) = day("date")? {
        for property in ["begin", "end"] {
            set_date(activity, property, &begin).map_err(throwable)?;
        }
    }
    let begin = date(activity, "begin").map_err(throwable)?;
    if let Some(end) = day("end")?
        && begin.is_none_or(|begin| end >= begin)
    {
        set_date(activity, "end", &end).map_err(throwable)?;
    }
    Ok(())
}

/// The first day of an activity.
fn first_day(activity: &Object) -> Result<String, Throwable> {
    let begin = date(activity, "begin").map_err(throwable)?;
    let begin = begin.map_or_else(|| midnight("today"), Ok);
    Ok(begin.map_err(throwable)?.format(DAY))
}

/// The form for an activity.
fn activity_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    activity: &Object,
    address: Value,
    recurrence: &'static str,
    shows_recurrence: bool,
) -> Result<FormRef, Throwable> {
    let can_edit_others =
        services.is_granted("edit_other_planner")? || services.is_granted("view_all_data")?;
    let options = php_array![
        "action" => address,
        "method" => "POST",
        INCLUDE_USER => can_edit_others,
        INCLUDE_RESERVATION => services.is_granted("plan_reservations_planner")?,
        recurrence => shows_recurrence,
    ];
    services
        .form_factory(request, &signed_in(services)?)?
        .create(ACTIVITY_FORM, Value::Object(activity.clone()), options)
        .map_err(throwable)
}

/// The value of a field of a form, if the form has the field.
fn field(form: &FormRef, name: &str) -> Result<Value, Throwable> {
    if !form.has(name) {
        return Ok(Value::Null);
    }
    let field = form.get(name).map_err(throwable)?;
    field.get_data().map_err(throwable)
}

fn render_form(
    services: &Services,
    request: &RequestHandle,
    form: &FormRef,
    activity: Object,
    more: PhpArray,
) -> Result<Response, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    let mut parameters = more;
    parameters.insert("form", view_object(&view));
    parameters.insert("activity", Value::Object(activity));
    render(services, request, "@Planner/form.html.twig", parameters)
}

/// `createActivity($request)`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let own_id = signed_in(services)?.id();
    let wanted = Source::Query.number(request, "user")?;
    let user = match optional(services, USER, wanted)? {
        Some(user) => user,
        None => find(services, USER, own_id)?,
    };
    let user_id = id(&user).map_err(throwable)?;
    let activity = new_activity().map_err(throwable)?;
    write(&activity, "user", Value::Object(user)).map_err(throwable)?;
    fill_in_days(request, &activity)?;

    let is_off = Source::Query.read(request, |query| kimai_rs::controller::is_on(query, "off"));
    let reservation = Source::Query.number(request, "reservation")?;
    if is_off {
        set_time_off(&activity, true).map_err(throwable)?;
        write(&activity, "hoursPerDay", Value::Null).map_err(throwable)?;
    } else if services.is_granted("plan_reservations_planner")?
        && let Some(reservation) = selectable_reservation(services, reservation)?
    {
        set_reservation(&activity, Some(&reservation)).map_err(throwable)?;
    } else {
        fill_in_work(services, request, &activity)?;
    }
    check(services, CREATE, &activity)?;

    let address = php_array!["user" => user_id, "date" => first_day(&activity)?];
    let address = url(services, "planner_activity_create", address)?;
    let form = activity_form(
        services,
        request,
        &activity,
        address,
        INCLUDE_RECURRENCE,
        true,
    )?;
    if is_sent(request, &form)? {
        let database = &services.database;
        database.store(&activity).map_err(throwable)?;
        if let Value::Int(weeks) = field(&form, "recurrentWeeks")? {
            repeat(database, &activity, weeks).map_err(throwable)?;
        }
        flash_success(request, UPDATED)?;
        return redirect_to_week(services, &first_day(&activity)?);
    }
    let title = php_array!["title" => "planner.create_entry"];
    render_form(services, request, &form, activity, title)
}

/// `editActivity($activity, $request)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments)?;
    check(services, EDIT, &activity)?;
    let date = Source::Query.text(request, "date")?;
    let address = address(services, "planner_activity_edit", &activity, &date)?;
    // The form changes the activity.
    let previous = dates(&activity).map_err(throwable)?;
    let is_series = is_recurring(&activity).map_err(throwable)?;
    let form = activity_form(
        services,
        request,
        &activity,
        address,
        INCLUDE_RECURRENCE_MODE,
        is_series,
    )?;
    if is_sent(request, &form)? {
        let database = &services.database;
        database.store(&activity).map_err(throwable)?;
        if is_series && field(&form, "edit_mode")? == "future".into() {
            update_future(database, &activity, previous.as_ref()).map_err(throwable)?;
        }
        flash_success(request, UPDATED)?;
        return redirect_to_week(services, &first_day(&activity)?);
    }
    let more = php_array!["title" => "planner.edit_entry", "date" => date];
    render_form(services, request, &form, activity, more)
}

/// The address of a route for an activity, with the day of the page.
fn address(
    services: &Services,
    route: &str,
    activity: &Object,
    date: &str,
) -> Result<Value, Throwable> {
    let mut parameters = php_array!["id" => id(activity).map_err(throwable)?];
    if !date.is_empty() {
        parameters.insert("date", date.into());
    }
    url(services, route, parameters)
}

/// The new customer and project of an activity that a user moves.
fn change_work(
    services: &Services,
    request: &RequestHandle,
    activity: &Object,
    customer: i64,
) -> Result<(), Throwable> {
    let refused = || access_denied("Access Denied.");
    let customer = optional(services, CUSTOMER, customer)?.ok_or_else(refused)?;
    check(services, "access", &customer)?;
    let wanted = Source::Form.number(request, "project")?;
    let project = optional(services, PROJECT, wanted)?;
    match &project {
        Some(project) => check(services, "access", project)?,
        None if wanted > 0 => return Err(refused()),
        None => {}
    }
    set_reservation(activity, None).map_err(throwable)?;
    let project = project.map_or(Value::Null, Value::Object);
    write(activity, "customer", Value::Object(customer)).map_err(throwable)?;
    write(activity, "project", project).map_err(throwable)
}

/// `moveActivity($activity, $request, $validator, $translator)`: a user moves
/// an activity in the table, or changes its length.
pub(super) fn change(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments)?;
    if !has_token(services, request, MOVE_TOKEN)? {
        return json(PhpArray::new(), FORBIDDEN);
    }
    check(services, EDIT, &activity)?;
    let day = |name| Ok::<_, Throwable>(midnight(&Source::Form.text(request, name)?).ok());
    let (Some(begin), Some(end)) = (day("begin")?, day("end")?) else {
        return json(PhpArray::new(), BAD_REQUEST);
    };
    set_date(&activity, "begin", &begin).map_err(throwable)?;
    set_date(&activity, "end", &end).map_err(throwable)?;

    let user = Source::Form.number(request, "user")?;
    let old_user = related(&activity, "user").map_err(throwable)?;
    let old_user = old_user.as_ref().map(id).transpose().map_err(throwable)?;
    if user > 0 && Some(user) != old_user {
        let user = find(services, USER, user)?;
        write(&activity, "user", Value::Object(user)).map_err(throwable)?;
    }
    let is_time_off = is_on(&activity, "timeOff").map_err(throwable)?;
    let reservation = Source::Form.number(request, "reservation")?;
    if reservation > 0 && !is_time_off {
        let Some(reservation) = selectable_reservation(services, reservation)? else {
            return json(PhpArray::new(), BAD_REQUEST);
        };
        set_reservation(&activity, Some(&reservation)).map_err(throwable)?;
    }
    let customer = Source::Form.number(request, "customer")?;
    if customer > 0 && reservation == 0 && !is_time_off {
        change_work(services, request, &activity, customer)?;
    }
    // The activity can have another user now.
    check(services, EDIT, &activity)?;
    if let Some(message) = objection(services, request, &activity)? {
        return json(php_array!["message" => message], UNPROCESSABLE);
    }
    services.database.store(&activity).map_err(throwable)?;
    let id = read(&activity, "id").map_err(throwable)?;
    json(php_array!["id" => id], 200)
}

/// Why the activity cannot be stored: a rule, or the same work on one of the
/// days.
fn objection(
    services: &Arc<Services>,
    request: &RequestHandle,
    activity: &Object,
) -> Result<Option<String>, Throwable> {
    let validator = services.entity_validator(request, &signed_in(services)?)?;
    let value = Value::Object(activity.clone());
    let violations = validator.validate(&value, None, None).map_err(throwable)?;
    if let Some(violation) = violations.iter().next() {
        return Ok(Some(
            violation
                .get_message()
                .to_php_string()
                .to_string_lossy()
                .into_owned(),
        ));
    }
    if !overlaps(&services.database, activity).map_err(throwable)? {
        return Ok(None);
    }
    let reservation = related(activity, "reservation").map_err(throwable)?;
    let message = if reservation.is_some() {
        "planner.overlapping_reservation"
    } else {
        "planner.overlapping"
    };
    let translator = RequestTranslator::new(locale(request));
    let domain = Some("validators");
    let message = translator.trans(Some(message.as_bytes()), &PhpArray::new(), domain, None);
    let message = message.map_err(throwable)?;
    Ok(Some(message.to_string_lossy().into_owned()))
}

/// `splitActivity($activity, $request)`.
pub(super) fn split(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments)?;
    if !has_token(services, request, MOVE_TOKEN)? {
        return json(PhpArray::new(), FORBIDDEN);
    }
    check(services, EDIT, &activity)?;
    let day = Source::Form.text(request, "date")?;
    // A day such as 30 February is no day.
    let is_day = midnight(&day).is_ok_and(|date| date.format(DAY) == day);
    let second = if is_day {
        repository::split(&services.database, &activity, &day).map_err(throwable)?
    } else {
        None
    };
    let Some(second) = second else {
        return json(PhpArray::new(), BAD_REQUEST);
    };
    let id_of = |activity| id(activity).map_err(throwable);
    let ids = php_array!["id" => id_of(&activity)?, "split" => id_of(&second)?];
    json(ids, 200)
}

/// `joinActivity($activity, $other, $request)`.
pub(super) fn join(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments)?;
    if !has_token(services, request, MOVE_TOKEN)? {
        return json(PhpArray::new(), FORBIDDEN);
    }
    let next = find(
        services,
        PLANNED_ACTIVITY,
        arguments.get(2).map_or(0, to_int),
    )?;
    // The second part is deleted.
    check(services, EDIT, &activity)?;
    check(services, DELETE, &next)?;
    if !repository::join(&services.database, &activity, &next).map_err(throwable)? {
        return json(PhpArray::new(), BAD_REQUEST);
    }
    let id = id(&activity).map_err(throwable)?;
    json(php_array!["id" => id], 200)
}

/// The form that asks if the next activities of the series are deleted too.
fn delete_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    address: &Value,
) -> Result<FormRef, Throwable> {
    let attributes = php_array![
        "data-form-event" => "kimai.plannerActivityUpdate",
        "data-msg-success" => DELETED,
        "data-msg-error" => "action.delete.error",
    ];
    let builder = services
        .form_factory(request, &signed_in(services)?)?
        .create_builder(
            form_type::CLASS,
            Value::Null,
            php_array!["attr" => attributes],
        )
        .map_err(throwable)?;
    let texts = ["planner.delete_single", "planner.delete_future"];
    let mode = series_choice(Value::Bool(false), texts);
    builder
        .add("delete_mode".into(), Some(choice_type::CLASS), mode)
        .map_err(throwable)?;
    let address = text(address).unwrap_or_default();
    builder.set_action(&address).map_err(throwable)?;
    builder.set_method("POST").map_err(throwable)?;
    builder.get_form().map_err(throwable)
}

/// `deleteActivity($activity, $request)`.
pub(super) fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = activity(services, arguments)?;
    check(services, DELETE, &activity)?;
    let mut day = Source::Query.text(request, "date")?;
    if day.is_empty() {
        day = Source::Form.text(request, "date")?;
    }
    let shown = Some(&day).filter(|day| !day.is_empty());
    let shown = shown.and_then(|day| midnight(day).ok());
    let shown = match shown {
        Some(day) => day.format(DAY),
        None => first_day(&activity)?,
    };
    let database = &services.database;
    if is_recurring(&activity).map_err(throwable)? {
        let address = address(services, "planner_activity_delete", &activity, &day)?;
        let form = delete_form(services, request, &address)?;
        if is_sent(request, &form)? {
            let with_future = field(&form, "delete_mode")? == "future".into();
            repository::delete(database, &activity, with_future).map_err(throwable)?;
            flash_success(request, DELETED)?;
            return redirect_to_week(services, &shown);
        }
        let view = form.create_view(None).map_err(throwable)?;
        let parameters = php_array![
            "activity" => Value::Object(activity),
            "form" => view_object(&view),
            "date" => day,
        ];
        return render(services, request, "@Planner/delete.html.twig", parameters);
    }
    let mut token = Source::Query.text(request, "token")?;
    if token.is_empty() {
        token = Source::Form.text(request, "token")?;
    }
    let name = format!("planner_delete_{}", id(&activity).map_err(throwable)?);
    if !is_token_valid(services, &name, &token)? {
        flash(request, "error", TOKEN_ERROR)?;
        return redirect_to_week(services, &shown);
    }
    repository::delete(database, &activity, false).map_err(throwable)?;
    flash_success(request, DELETED)?;
    redirect_to_week(services, &shown)
}
