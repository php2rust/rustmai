//! `Controller/ReservationController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, find, flash, render, signed_in, url,
};
use kimai_rs::doctrine::entity::{id, id_of, write};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{DELETED, TOKEN_ERROR, UPDATED, flash_success, has_token, redirect};
use crate::entity::{RESERVATION, is_on};
use crate::form::RESERVATION_FORM;
use crate::repository::{
    count_plannings, create_reservation, delete_reservation, move_reservation, reservations,
};

const CLASS: &str = "KimaiPlugin\\PlannerBundle\\Controller\\ReservationController";
const PERMISSION: &str = "manage_reservations_planner";
const ROUTE: &str = "planner_reservations";
const TOKEN: &str = "planner_reservation_action";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let id = || vec![Parameter::new("id").typed("int")];
    let place = vec![
        Parameter::new("id").typed("int"),
        Parameter::new("direction").typed("string"),
    ];
    Class::new(CLASS)
        .with_method(method("index", vec![], index))
        .with_method(method("create", vec![], create))
        .with_method(method("edit", id(), edit))
        .with_method(method("archive", id(), archive))
        .with_method(method("delete", id(), delete))
        .with_method(method("move", place, change_place))
}

/// The reservation of the page. PHP finds it before it checks the right.
fn reservation(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let reservation = find(services, RESERVATION, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, PERMISSION)?;
    Ok(reservation)
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let database = &services.database;
    let reservations = reservations(database, true).map_err(throwable)?;
    let plannings = count_plannings(database).map_err(throwable)?;
    let parameters = php_array![
        "reservations" => PhpArray::list(reservations.into_iter().map(Value::Object)),
        "plannings" => PhpArray::from_iter(plannings.into_iter().map(|(id, count)| (id, Value::Int(count)))),
        "token" => TOKEN,
    ];
    render(
        services,
        request,
        "@Planner/reservation/index.html.twig",
        parameters,
    )
}

/// `create($request)`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let reservation = construct(RESERVATION, &[]).map_err(throwable)?;
    save(services, request, &reservation)
}

/// `edit($reservation, $request)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    save(services, request, &reservation(services, arguments)?)
}

fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    reservation: &Object,
) -> Result<Response, Throwable> {
    let id = id_of(reservation).map_err(throwable)?;
    let action = match id {
        Some(id) => url(services, "planner_reservation_edit", php_array!["id" => id])?,
        None => url(services, "planner_reservation_create", PhpArray::new())?,
    };
    let value = Value::Object(reservation.clone());
    let options = php_array!["action" => action];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(RESERVATION_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        let database = &services.database;
        match id {
            Some(_) => database.store(reservation),
            None => create_reservation(database, reservation),
        }
        .map_err(throwable)?;
        flash_success(request, UPDATED)?;
        return redirect(services, ROUTE, PhpArray::new());
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array!["form" => view_object(&view), "reservation" => value];
    render(
        services,
        request,
        "@Planner/reservation/edit.html.twig",
        parameters,
    )
}

/// `isValidToken($request)`.
fn is_valid(services: &Services, request: &RequestHandle) -> Result<bool, Throwable> {
    let is_valid = has_token(services, request, TOKEN)?;
    if !is_valid {
        flash(request, "error", TOKEN_ERROR)?;
    }
    Ok(is_valid)
}

/// `archive($reservation, $request)`: puts it in the archive, or back.
fn archive(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let reservation = reservation(services, arguments)?;
    if is_valid(services, request)? {
        let is_archived = is_on(&reservation, "archived").map_err(throwable)?;
        write(&reservation, "archived", Value::Bool(!is_archived))
            .and_then(|()| services.database.store(&reservation))
            .map_err(throwable)?;
        flash_success(request, UPDATED)?;
    }
    redirect(services, ROUTE, PhpArray::new())
}

/// `delete($reservation, $request)`: only if nothing is planned with it.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let reservation = reservation(services, arguments)?;
    if is_valid(services, request)? {
        let database = &services.database;
        let plannings = count_plannings(database).map_err(throwable)?;
        let id = id(&reservation).map_err(throwable)?;
        if plannings.contains_key(&id) {
            flash(request, "error", "planner.reservation.delete_in_use")?;
        } else {
            delete_reservation(database, &reservation).map_err(throwable)?;
            flash_success(request, DELETED)?;
        }
    }
    redirect(services, ROUTE, PhpArray::new())
}

/// `move($reservation, $direction, $request)`.
fn change_place(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let reservation = reservation(services, arguments)?;
    if is_valid(services, request)? {
        let goes_up = arguments.get(2) == Some(&"up".into());
        move_reservation(&services.database, &reservation, goes_up).map_err(throwable)?;
    }
    redirect(services, ROUTE, PhpArray::new())
}
