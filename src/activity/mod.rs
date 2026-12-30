//! `src/Entity/Activity.php` and `src/Activity/*.php`: the methods that
//! change an activity, and the service that stores it.

pub mod service;

use php2rs_compatibility_tools::value::{Object, Thrown};
use php2rs_doctrine_orm::object::{register_method, void_method};

use crate::doctrine::entity::change;
use crate::doctrine::mapping::{ACTIVITY, TEAM};
use crate::doctrine::methods::{budget_setters, entity, setter, start};

/// `addTeam()`, `removeTeam()` and the same methods of the team: both sides
/// know each other.
///
/// # Errors
///
/// What the database reports.
pub fn link(activity: &Object, team: &Object, adds: bool) -> Result<(), Thrown> {
    change(activity, "teams", team, adds)?;
    change(team, "activities", activity, adds)?;
    Ok(())
}

/// The setters that only give a property its value.
const PLAIN: [(&str, &str); 8] = [
    ("setProject", "project"),
    ("setName", "name"),
    ("setNumber", "number"),
    ("setComment", "comment"),
    ("setInvoiceText", "invoiceText"),
    ("setColor", "color"),
    ("setVisible", "visible"),
    ("setBillable", "billable"),
];

/// Declares the methods that change an activity. The getters are in
/// [`crate::doctrine::getters`].
pub fn register() {
    let declare = |class, name, body| register_method(class, name, body);
    declare(ACTIVITY, "__construct", void_method(|this, _| start(this)));
    for (name, property) in PLAIN {
        setter(ACTIVITY, name, property);
    }
    budget_setters(ACTIVITY);
    for (name, adds) in [("addTeam", true), ("removeTeam", false)] {
        let method = void_method(move |this, call| link(this, &entity(call)?, adds));
        declare(ACTIVITY, name, method);
    }
    for (name, adds) in [("addActivity", true), ("removeActivity", false)] {
        let method = void_method(move |this, call| link(&entity(call)?, this, adds));
        declare(TEAM, name, method);
    }
}
