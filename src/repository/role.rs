//! `src/Repository/RoleRepository.php` and
//! `src/Repository/RolePermissionRepository.php`.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;

use super::details::delete as delete_entity;
use super::{objects, user};
use crate::doctrine::entity::{id, read, text, write};
use crate::doctrine::mapping::{ROLE, ROLE_PERMISSION};
use crate::user::remove_role;

/// `findAll()`.
///
/// # Errors
///
/// What the database reports.
pub fn all(manager: &EntityManager) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("r")])?
        .from(ROLE, "r", None)?;
    objects(&builder)
}

/// `findRolePermission($role, $permission)`, or a new entity.
///
/// # Errors
///
/// What the database reports.
pub fn permission(
    manager: &EntityManager,
    role: &Object,
    permission: &str,
) -> Result<Object, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("p")])?
        .from(ROLE_PERMISSION, "p", None)?
        .and_where(vec![
            expr.eq("p.role", ":role").into(),
            expr.eq("p.permission", ":permission").into(),
        ])?
        .set_parameter("role", id(role)?, None)
        .set_parameter("permission", permission, None);
    if let Some(found) = objects(&builder)?.into_iter().next() {
        return Ok(found);
    }
    let new = construct(ROLE_PERMISSION, &[])?;
    write(&new, "role", Value::Object(role.clone()))?;
    write(&new, "permission", permission.into())?;
    Ok(new)
}

/// `deleteRole($role)`, after all users lose the role.
///
/// # Errors
///
/// What the database reports.
pub fn delete(manager: &EntityManager, role: &Object) -> Result<(), Thrown> {
    let name = text(&read(role, "name")?);
    delete_entity(manager, role, || {
        // The names of the roles are a list in the table of the users.
        let Some(name) = &name else {
            return Ok(());
        };
        for user in user::find_with_role(manager, name)? {
            remove_role(&user, name)?;
            manager.persist(&user)?;
        }
        Ok(())
    })
}
