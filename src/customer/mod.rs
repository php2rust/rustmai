//! `src/Entity/Customer.php` and `src/Customer/*.php`: the methods that
//! change a customer, and the service that stores it.

pub mod service;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::{self, ArrayCollectionObject};
use php2rs_doctrine_orm::object::{Call, register_method, void_method};
use php2rs_doctrine_orm::run_now::run_now;

use crate::doctrine::entity::{read, write};
use crate::doctrine::mapping::{CUSTOMER, TEAM};

/// `Customer::__construct($name)`.
fn construct(customer: &Object, name: Value) -> Result<(), Thrown> {
    write(customer, "name", name)?;
    for property in ["meta", "teams"] {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(customer, property, Value::Object(empty))?;
    }
    let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    let now = DateTimeImmutable::now().set_timezone(&utc);
    write(customer, "createdAt", Value::new_object(now))
}

/// Adds an entity to the collection of another one, or removes it. The
/// result tells if the collection changed.
fn change(entity: &Object, property: &str, other: &Object, adds: bool) -> Result<bool, Thrown> {
    let (collection, other) = (read(entity, property)?, Value::Object(other.clone()));
    if run_now(collection_object::contains(&collection, &other))? == adds {
        return Ok(false);
    }
    if adds {
        collection_object::add(&collection, other)?;
    } else {
        run_now(collection_object::remove_element(&collection, &other))?;
    }
    Ok(true)
}

/// `addTeam()`, `removeTeam()` and the same methods of the team: both sides
/// know each other.
fn link(customer: &Object, team: &Object, adds: bool) -> Result<(), Thrown> {
    change(customer, "teams", team, adds)?;
    change(team, "customers", customer, adds)?;
    Ok(())
}

/// The entity of an argument.
fn entity(call: Call<'_>) -> Result<Object, Thrown> {
    match call.argument(0) {
        Value::Object(entity) => Ok(entity),
        _ => Err(Thrown::new("TypeError", "The argument is no entity.", 0)),
    }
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

/// The setters that only give a property its value.
const PLAIN: [(&str, &str); 28] = [
    ("setName", "name"),
    ("setNumber", "number"),
    ("setComment", "comment"),
    ("setCompany", "company"),
    ("setVatId", "vatId"),
    ("setContact", "contact"),
    ("setAddress", "address"),
    ("setAddressLine1", "addressLine1"),
    ("setAddressLine2", "addressLine2"),
    ("setAddressLine3", "addressLine3"),
    ("setPostCode", "postCode"),
    ("setCity", "city"),
    ("setCountry", "country"),
    ("setLanguage", "language"),
    ("setCurrency", "currency"),
    ("setPhone", "phone"),
    ("setFax", "fax"),
    ("setMobile", "mobile"),
    ("setEmail", "email"),
    ("setHomepage", "homepage"),
    ("setTimezone", "timezone"),
    ("setInvoiceTemplate", "invoiceTemplate"),
    ("setInvoiceText", "invoiceText"),
    ("setInvoiceEmail", "invoiceEmail"),
    ("setBuyerReference", "buyerReference"),
    ("setColor", "color"),
    ("setVisible", "visible"),
    ("setBillable", "billable"),
];

/// Declares the methods that change a customer. The getters are in
/// [`crate::doctrine::getters`].
pub fn register() {
    let declare = |class, name, body| register_method(class, name, body);
    let constructor = void_method(|this, call| construct(this, call.argument(0)));
    declare(CUSTOMER, "__construct", constructor);
    for (name, property) in PLAIN {
        let setter = void_method(move |this, call| write(this, property, call.argument(0)));
        declare(CUSTOMER, name, setter);
    }
    let set_budget =
        void_method(|this, call| write(this, "budget", to_float(&call.argument(0)).into()));
    declare(CUSTOMER, "setBudget", set_budget);
    let set_time_budget =
        void_method(|this, call| write(this, "timeBudget", to_int(&call.argument(0)).into()));
    declare(CUSTOMER, "setTimeBudget", set_time_budget);
    let set_type = void_method(|this, call| set_budget_type(this, call.argument(0)));
    declare(CUSTOMER, "setBudgetType", set_type);
    for (name, adds) in [("addTeam", true), ("removeTeam", false)] {
        let method = void_method(move |this, call| link(this, &entity(call)?, adds));
        declare(CUSTOMER, name, method);
    }
    for (name, adds) in [("addCustomer", true), ("removeCustomer", false)] {
        let method = void_method(move |this, call| link(&entity(call)?, this, adds));
        declare(TEAM, name, method);
    }
}
