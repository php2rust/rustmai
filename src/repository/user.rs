//! `src/Repository/UserRepository.php`.

use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::BOOLEAN;
use super::query::Viewer;
use super::{details, list};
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
