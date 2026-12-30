//! `src/Repository/UserRepository.php`.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::BOOLEAN;
use super::query::Viewer;
use super::{details, list, load, objects};
use crate::doctrine::mapping::USER;

/// `addPermissionCriteria($qb, $user)`: all users, or the members of the
/// teams that the user leads and the user.
fn add_permissions(builder: &mut QueryBuilder, viewer: &Viewer) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let expr = builder.expr();
    let either = expr.or_x(Vec::new())?;
    let led: Vec<_> = viewer.teams.iter().filter(|team| team.is_led).collect();
    if !led.is_empty() {
        let mut members: Vec<i64> = Vec::new();
        for id in led.iter().flat_map(|team| &team.members) {
            if !members.contains(id) {
                members.push(*id);
            }
        }
        builder.set_parameter("teamMember", list(&members), None);
        either.add(expr.r#in("u.id", ":teamMember")?)?;
    }
    either.add(expr.eq("u.id", ":self"))?;
    builder
        .set_parameter("self", viewer.id, None)
        .and_where(vec![either.into()])?;
    Ok(())
}

/// `getUsersForQuery($query)` of a report: all users that are no system
/// accounts and that this user can see, or those of them with an id of
/// `members`.
///
/// # Errors
///
/// What the database reports.
pub fn find_for_report(
    manager: &EntityManager,
    viewer: &Viewer,
    members: Option<&[i64]>,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by("u.username", Some("ASC".into()))?;
    add_permissions(&mut builder, viewer)?;
    if let Some(members) = members {
        builder
            .and_where(vec![expr.r#in("u.id", ":searchTeams")?.into()])?
            .set_parameter("searchTeams", list(members), None);
    }
    builder
        .and_where(vec![expr.eq("u.systemAccount", ":system").into()])?
        .set_parameter("system", false, Some(BOOLEAN.into()));
    objects(&builder)
}

/// `getUsersForQuery(new UserQuery())` without a current user: all enabled
/// users.
///
/// # Errors
///
/// What the database reports.
pub fn find_enabled(manager: &EntityManager) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_enabled = builder.expr().eq("u.enabled", ":enabled");
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by("u.username", Some("ASC".into()))?
        .and_where(vec![is_enabled.into()])?
        .set_parameter("enabled", true, Some(BOOLEAN.into()));
    let users = objects(&builder)?;
    load(
        manager,
        USER,
        &users,
        &[("entity.preferences", "preferences")],
    )?;
    Ok(users)
}

/// `findUsersWithRole($role)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_with_role(manager: &EntityManager, role: &str) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    // The roles are a JSON list. With the quotes, a part of a name is not
    // found.
    let has_role = builder.expr().like("u.roles", ":role");
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by("u.username", Some("ASC".into()))?
        .and_where(vec![has_role.into()])?
        .set_parameter("role", format!("%\"{role}\"%"), None);
    objects(&builder)
}

/// `countUsersForQuery(new UserQuery())`: how many enabled users this user can
/// see.
///
/// # Errors
///
/// What the database reports.
pub fn count_visible(manager: &EntityManager, viewer: &Viewer) -> Result<i64, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_enabled = builder.expr().eq("u.enabled", ":enabled");
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?;
    add_permissions(&mut builder, viewer)?;
    builder.and_where(vec![is_enabled.into()])?.set_parameter(
        "enabled",
        true,
        Some(BOOLEAN.into()),
    );
    details::count_distinct("u.id", builder)
}
