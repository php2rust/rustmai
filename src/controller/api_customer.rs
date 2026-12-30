//! `src/API/CustomerController.php`: the customers in the API.
//!
//! Only the routes that the page of a customer uses for its rates and
//! comments are ported.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, deny_access_unless_granted_on};
use crate::api::{entity, no_content, response};
use crate::doctrine::entity::{id, read, related, write};
use crate::doctrine::mapping::{CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE};
use crate::error::throwable;
use crate::services::Services;

const CLASS: &str = "App\\API\\CustomerController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let ids = |detail| {
        let id = |name| Parameter::new(name).typed("int");
        vec![id("id"), id(detail)]
    };
    let delete_rate = action(
        services,
        CLASS,
        "deleteRateAction",
        ids("rateId"),
        delete_rate,
    );
    let toggle_pin = action(
        services,
        CLASS,
        "toggleCommentPin",
        ids("comment"),
        toggle_pin,
    );
    let delete_comment = action(
        services,
        CLASS,
        "deleteCommentAction",
        ids("comment"),
        delete_comment,
    );
    Class::new(CLASS)
        .with_method(delete_rate)
        .with_method(toggle_pin)
        .with_method(delete_comment)
}

/// The customer of the first argument, and a rate or a comment of the second
/// one.
fn entities(
    services: &Services,
    arguments: &[Value],
    class: &str,
) -> Result<(Object, Object), Throwable> {
    let id = |position| arguments.get(position).map_or(0, to_int);
    let customer = find(services, CUSTOMER, id(1))?;
    let detail = find(services, class, id(2))?;
    Ok((customer, detail))
}

/// Refuses a user who does not have each of the permissions for the customer.
fn deny_unless_granted(
    services: &Services,
    customer: &Object,
    attributes: &[&str],
) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "API")?;
    let subject = Value::Object(customer.clone());
    for attribute in attributes {
        deny_access_unless_granted_on(services, attribute, &subject)?;
    }
    Ok(())
}

/// A rate or a comment is of this customer.
fn belongs(detail: &Object, customer: &Object) -> Result<bool, Thrown> {
    let owner = related(detail, "customer")?;
    let owner = owner.as_ref().map(id).transpose()?;
    Ok(owner == Some(id(customer)?))
}

/// The comment of the arguments, if the user can change it.
fn granted_comment(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let (customer, comment) = entities(services, arguments, CUSTOMER_COMMENT)?;
    deny_unless_granted(services, &customer, &["view", "edit", "comments"])?;
    if belongs(&comment, &customer).map_err(throwable)? {
        return Ok(comment);
    }
    let comment = id(&comment).map_err(throwable)?;
    let customer = id(&customer).map_err(throwable)?;
    let message = format!("Comment {comment} does not belong to customer {customer}");
    Err(throwable(SecurityError::access_denied(message)))
}

/// `deleteRateAction($customer, $rate)`.
fn delete_rate(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (customer, rate) = entities(services, arguments, CUSTOMER_RATE)?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_unless_granted(services, &customer, &["edit"])?;
    if !belongs(&rate, &customer).map_err(throwable)? {
        let not_found = HttpException::not_found(HttpArgs::message("Not Found"));
        return Err(not_found.throwable());
    }
    services.database.remove(&rate).map_err(throwable)?;
    no_content()
}

/// `toggleCommentPin($customer, $comment)`.
fn toggle_pin(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let comment = granted_comment(services, arguments)?;
    let toggle = || {
        let is_pinned = read(&comment, "pinned")?.is_truthy();
        write(&comment, "pinned", Value::Bool(!is_pinned))?;
        services.database.store(&comment)?;
        entity::comment(&comment)
    };
    response(&toggle().map_err(throwable)?)
}

/// `deleteCommentAction($customer, $comment)`.
fn delete_comment(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let comment = granted_comment(services, arguments)?;
    services.database.remove(&comment).map_err(throwable)?;
    no_content()
}
