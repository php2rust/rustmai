//! `src/Entity/Customer.php` and `src/Customer/*.php`: the methods that
//! change a customer, and the service that stores it.

pub mod service;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{register_method, void_method};

use crate::doctrine::entity::{change, write};
use crate::doctrine::mapping::{CUSTOMER, TEAM};
use crate::doctrine::methods::{budget_setters, entity, start};

/// `Customer::__construct($name)`.
fn construct(customer: &Object, name: Value) -> Result<(), Thrown> {
    write(customer, "name", name)?;
    start(customer)
}

/// `addTeam()`, `removeTeam()` and the same methods of the team: both sides
/// know each other.
///
/// # Errors
///
/// What the database reports.
pub fn link(customer: &Object, team: &Object, adds: bool) -> Result<(), Thrown> {
    change(customer, "teams", team, adds)?;
    change(team, "customers", customer, adds)?;
    Ok(())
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
    budget_setters(CUSTOMER);
    for (name, adds) in [("addTeam", true), ("removeTeam", false)] {
        let method = void_method(move |this, call| link(this, &entity(call)?, adds));
        declare(CUSTOMER, name, method);
    }
    for (name, adds) in [("addCustomer", true), ("removeCustomer", false)] {
        let method = void_method(move |this, call| link(&entity(call)?, this, adds));
        declare(TEAM, name, method);
    }
}
