//! The methods of `src/Entity/CommentTableTypeTrait.php` and
//! `src/Entity/Rate.php`, for each entity that has comments and rates.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{Call, method, register_method, void_method};

use super::entity::{read, write};
use super::mapping::{CUSTOMER_COMMENT, CUSTOMER_RATE};

/// Declares a method that gives the value of a property.
pub(crate) fn getter(class: &str, name: &str, property: &'static str) {
    register_method(class, name, method(move |this, _| read(this, property)));
}

/// Declares a method that changes a property.
pub(crate) fn setter(class: &str, name: &str, property: &'static str) {
    let body = void_method(move |this, call| write(this, property, call.argument(0)));
    register_method(class, name, body);
}

/// The entity of an argument.
pub(crate) fn entity(call: Call<'_>) -> Result<Object, Thrown> {
    match call.argument(0) {
        Value::Object(entity) => Ok(entity),
        _ => Err(Thrown::new("TypeError", "The argument is no entity.", 0)),
    }
}

/// `__construct($entity)` of a comment.
fn construct(comment: &Object, owner: &str, entity: Value) -> Result<(), Thrown> {
    let now = DateTime::object(DateTimeImmutable::now());
    write(comment, "createdAt", now)?;
    write(comment, owner, entity)
}

/// The methods of a comment on the entity in the property `owner`.
fn register_comment(class: &str, owner: &'static str) {
    let constructor = void_method(move |this, call| construct(this, owner, call.argument(0)));
    register_method(class, "__construct", constructor);
    getter(class, "getId", "id");
    for (get, set, property) in [
        ("getMessage", "setMessage", "message"),
        ("getCreatedBy", "setCreatedBy", "createdBy"),
        ("getCreatedAt", "setCreatedAt", "createdAt"),
        ("isPinned", "setPinned", "pinned"),
    ] {
        getter(class, get, property);
        setter(class, set, property);
    }
}

/// The methods of a rate.
fn register_rate(class: &str) {
    getter(class, "getId", "id");
    for (get, set, property) in [
        ("getUser", "setUser", "user"),
        ("getInternalRate", "setInternalRate", "internalRate"),
        ("isFixed", "setIsFixed", "isFixed"),
    ] {
        getter(class, get, property);
        setter(class, set, property);
    }
    getter(class, "getRate", "rate");
    let set_rate = void_method(|this, call| {
        let rate = to_float(&call.argument(0));
        write(this, "rate", Value::Float(rate))
    });
    register_method(class, "setRate", set_rate);
}

/// Declares the methods, one time for the process.
pub fn register() {
    register_comment(CUSTOMER_COMMENT, "customer");
    getter(CUSTOMER_COMMENT, "getCustomer", "customer");
    register_rate(CUSTOMER_RATE);
    getter(CUSTOMER_RATE, "getCustomer", "customer");
    setter(CUSTOMER_RATE, "setCustomer", "customer");
}
