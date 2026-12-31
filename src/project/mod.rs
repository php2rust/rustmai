//! `src/Entity/Project.php` and `src/Project/*.php`: the methods that change
//! a project, and the service that stores it.

pub mod duplication;
pub mod service;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{register_method, void_method};

use crate::doctrine::entity::{change, read, related, write};
use crate::doctrine::mapping::{PROJECT, TEAM};
use crate::doctrine::methods::{budget_setters, entity, setter, start};

/// `addTeam()`, `removeTeam()` and the same methods of the team: both sides
/// know each other.
///
/// # Errors
///
/// What the database reports.
pub fn link(project: &Object, team: &Object, adds: bool) -> Result<(), Thrown> {
    change(project, "teams", team, adds)?;
    change(team, "projects", project, adds)?;
    Ok(())
}

/// `setOrderDate()`, `setStart()` and `setEnd()`: the time zone of the date
/// becomes that of the project.
pub fn set_date(project: &Object, property: &str, value: Value) -> Result<(), Thrown> {
    if let Some(date) = date_of(&value) {
        write(
            project,
            "timezone",
            Value::from(date.get_timezone().get_name()),
        )?;
    }
    write(project, property, value)
}

/// `setLockedUntil($lockedUntil)`: only the day counts.
fn set_locked_until(project: &Object, value: &Value) -> Result<(), Thrown> {
    let day = match date_of(value) {
        Some(date) => {
            let day = date.set_time(0, 0, 0, 0);
            Value::new_object(day.map_err(|error| thrown(&error))?)
        }
        None => Value::Null,
    };
    write(project, "lockedUntil", day)
}

/// `isVisibleAtDate($date)`.
///
/// # Errors
///
/// What the database reports.
pub fn is_visible_at(project: &Object, date: &DateTimeImmutable) -> Result<bool, Thrown> {
    let is_visible = |entity: &Object| Ok::<_, Thrown>(read(entity, "visible")?.is_truthy());
    let customer = related(project, "customer")?;
    if !is_visible(project)? || !customer.as_ref().map_or(Ok(true), is_visible)? {
        return Ok(false);
    }
    let start = date_of(&read(project, "start")?);
    let end = date_of(&read(project, "end")?);
    Ok(start.is_none_or(|start| *date >= start) && end.is_none_or(|end| *date <= end))
}

/// The setters that only give a property its value.
const PLAIN: [(&str, &str); 10] = [
    ("setCustomer", "customer"),
    ("setName", "name"),
    ("setNumber", "number"),
    ("setComment", "comment"),
    ("setOrderNumber", "orderNumber"),
    ("setInvoiceText", "invoiceText"),
    ("setGlobalActivities", "globalActivities"),
    ("setColor", "color"),
    ("setVisible", "visible"),
    ("setBillable", "billable"),
];

/// Declares the methods that change a project. The getters are in
/// [`crate::doctrine::getters`].
pub fn register() {
    let declare = |class, name, body| register_method(class, name, body);
    declare(PROJECT, "__construct", void_method(|this, _| start(this)));
    for (name, property) in PLAIN {
        setter(PROJECT, name, property);
    }
    for (name, property) in [
        ("setOrderDate", "orderDate"),
        ("setStart", "start"),
        ("setEnd", "end"),
    ] {
        let set = void_method(move |this, call| set_date(this, property, call.argument(0)));
        declare(PROJECT, name, set);
    }
    let set_locked = void_method(|this, call| set_locked_until(this, &call.argument(0)));
    declare(PROJECT, "setLockedUntil", set_locked);
    budget_setters(PROJECT);
    for (name, adds) in [("addTeam", true), ("removeTeam", false)] {
        let method = void_method(move |this, call| link(this, &entity(call)?, adds));
        declare(PROJECT, name, method);
    }
    for (name, adds) in [("addProject", true), ("removeProject", false)] {
        let method = void_method(move |this, call| link(&entity(call)?, this, adds));
        declare(TEAM, name, method);
    }
}
