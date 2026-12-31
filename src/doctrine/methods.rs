//! The methods of `src/Entity/CommentTableTypeTrait.php`,
//! `src/Entity/Rate.php` and `src/Entity/BudgetTrait.php`, for each entity
//! that has comments, rates and budgets.

use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{Call, method, register_method, void_method};

use super::entity::{read, text, write};
use super::mapping::{
    ACTIVITY_RATE, CUSTOMER_COMMENT, CUSTOMER_RATE, PROJECT_COMMENT, PROJECT_RATE,
};

/// Declares a method that gives the value of a property.
pub(crate) fn getter(class: &str, name: &str, property: &'static str) {
    register_method(class, name, method(move |this, _| read(this, property)));
}

/// Declares a method that changes a property.
pub(crate) fn setter(class: &str, name: &str, property: &'static str) {
    let body = void_method(move |this, call| write(this, property, call.argument(0)));
    register_method(class, name, body);
}

/// The error of PHP for the first argument of a method that has another type.
/// Its call frame tells the property accessor that this method refused the
/// value.
pub(crate) fn argument_error(
    class: &str,
    method: &str,
    parameter: &str,
    expected: &str,
    given: &str,
) -> Thrown {
    let message = format!(
        "{class}::{method}(): Argument #1 (${parameter}) must be of type {expected}, {given} given"
    );
    let frame = php_array!["function" => method, "class" => class, "type" => "->"];
    let trace = PhpArray::list([Value::Array(frame)]);
    Thrown::new("TypeError", message, 0).with_property("trace", Value::Array(trace))
}

/// The text of an argument that cannot be `null`.
pub(crate) fn required_text(
    value: &Value,
    class: &str,
    method: &str,
    parameter: &str,
) -> Result<String, Thrown> {
    let refused = || argument_error(class, method, parameter, "string", "null");
    text(value).ok_or_else(refused)
}

/// Declares a method that changes a text, which cannot be `null`. The
/// parameter has the name of the property.
pub(crate) fn text_setter(class: &'static str, name: &'static str, property: &'static str) {
    let body = void_method(move |this, call| {
        let value = required_text(&call.argument(0), class, name, property)?;
        write(this, property, value.into())
    });
    register_method(class, name, body);
}

/// The entity of an argument.
pub(crate) fn entity(call: Call<'_>) -> Result<Object, Thrown> {
    match call.argument(0) {
        Value::Object(entity) => Ok(entity),
        _ => Err(Thrown::new("TypeError", "The argument is no entity.", 0)),
    }
}

/// What the constructors of customers, projects and activities have in
/// common.
pub(crate) fn start(entity: &Object) -> Result<(), Thrown> {
    for property in ["meta", "teams"] {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(entity, property, Value::Object(empty))?;
    }
    let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    let now = DateTimeImmutable::now().set_timezone(&utc);
    write(entity, "createdAt", Value::new_object(now))
}

/// `setBudgetType($budgetType)`.
fn set_budget_type(entity: &Object, budget_type: Value) -> Result<(), Thrown> {
    let name = budget_type.to_php_string().unwrap_or_default();
    if !budget_type.is_null() && *name != *b"month" {
        let message = format!("Unknown budget type: {}", name.to_string_lossy());
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    write(entity, "budgetType", budget_type)
}

/// Declares the setters of an entity with a budget.
pub(crate) fn budget_setters(class: &str) {
    let set_budget =
        void_method(|this, call| write(this, "budget", to_float(&call.argument(0)).into()));
    register_method(class, "setBudget", set_budget);
    let set_time_budget =
        void_method(|this, call| write(this, "timeBudget", to_int(&call.argument(0)).into()));
    register_method(class, "setTimeBudget", set_time_budget);
    let set_type = void_method(|this, call| set_budget_type(this, call.argument(0)));
    register_method(class, "setBudgetType", set_type);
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
    for (class, owner, get) in [
        (CUSTOMER_COMMENT, "customer", "getCustomer"),
        (PROJECT_COMMENT, "project", "getProject"),
    ] {
        register_comment(class, owner);
        getter(class, get, owner);
    }
    for (class, owner, get, set) in [
        (CUSTOMER_RATE, "customer", "getCustomer", "setCustomer"),
        (PROJECT_RATE, "project", "getProject", "setProject"),
        (ACTIVITY_RATE, "activity", "getActivity", "setActivity"),
    ] {
        register_rate(class);
        getter(class, get, owner);
        setter(class, set, owner);
    }
}
