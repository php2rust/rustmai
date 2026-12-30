//! `src/Entity/Role.php`, `src/Entity/RolePermission.php` and
//! `src/Security/RoleService.php`: the roles of the users.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};

use crate::doctrine::entity::{read, read_text, text, write};
use crate::doctrine::mapping::{ROLE, ROLE_PERMISSION};
use crate::doctrine::methods::{getter, setter};
use crate::repository::role::all;
use crate::user::{ROLE_ADMIN, ROLE_SUPER_ADMIN, ROLE_TEAMLEAD, ROLE_USER};

/// `%kimai.system_roles%`: nobody can delete these.
pub const SYSTEM_ROLES: [&str; 4] = [ROLE_USER, ROLE_TEAMLEAD, ROLE_ADMIN, ROLE_SUPER_ADMIN];

/// Declares the methods of the two entities.
pub fn register() {
    for (class, name, property) in [
        (ROLE, "getId", "id"),
        (ROLE, "getName", "name"),
        (ROLE_PERMISSION, "getId", "id"),
        (ROLE_PERMISSION, "getRole", "role"),
        (ROLE_PERMISSION, "getPermission", "permission"),
        (ROLE_PERMISSION, "isAllowed", "allowed"),
    ] {
        getter(class, name, property);
    }
    for (name, property) in [
        ("setRole", "role"),
        ("setPermission", "permission"),
        ("setAllowed", "allowed"),
    ] {
        setter(ROLE_PERMISSION, name, property);
    }
    let set_name = void_method(|this, call| {
        let name = text(&call.argument(0)).map(|name| name.to_ascii_uppercase());
        write(this, "name", name.map_or(Value::Null, Value::from))
    });
    register_method(ROLE, "setName", set_name);
    let is_user = method(|this, _| Ok(Value::Bool(read_text(this, "name")? == ROLE_USER)));
    register_method(ROLE, "isUser", is_user);
}

/// A new role.
///
/// # Errors
///
/// The entity is not declared.
pub fn new(name: &str) -> Result<Object, Thrown> {
    let role = construct(ROLE, &[])?;
    write(&role, "name", name.to_ascii_uppercase().into())?;
    Ok(role)
}

/// `getAvailableNames()`: the names of all roles, in capital letters. Those of
/// the application come first.
///
/// # Errors
///
/// What the database reports.
pub fn available_names(manager: &EntityManager) -> Result<Vec<String>, Thrown> {
    let mut names: Vec<_> = SYSTEM_ROLES.map(str::to_owned).into();
    for role in all(manager)? {
        if let Some(name) = text(&read(&role, "name")?) {
            let name = name.to_ascii_uppercase();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}
