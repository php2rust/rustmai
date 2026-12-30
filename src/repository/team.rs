//! `src/Repository/TeamRepository.php`.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::add_lead;
use super::query::TeamQuery;
use super::{details, list, load_members, objects};
use crate::doctrine::mapping::TEAM;
use crate::pagination::Page;

/// `TeamService::hasTeams()`.
///
/// # Errors
///
/// What the database reports.
pub fn exist(manager: &EntityManager) -> Result<bool, Thrown> {
    Ok(details::count(manager, TEAM)? > 0)
}

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid.
pub fn query_builder(manager: &EntityManager, query: &TeamQuery) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("t")])?
        .from(TEAM, "t", None)?;
    if !query.users.is_empty() {
        let has_user = expr.r#in("qMembers.user", ":user")?;
        builder
            .left_join("t.members", "qMembers", None, None, None)?
            .or_where(vec![has_user.into()])?
            .set_parameter("user", list(&query.users), None);
    }
    let column = format!("t.{}", query.base.order_by);
    let order = query.base.order.keyword();
    builder.add_order_by(column, Some(order.into()))?;
    if let Some(search) = &query.base.search_term {
        // Here `%` and `_` are wildcards, as in the original.
        let has_name = expr.like("t.name", ":likeContains");
        builder
            .and_where(vec![expr.or_x(vec![has_name.into()])?.into()])?
            .set_parameter("likeContains", format!("%{}%", search.original()), None);
    }
    add_lead(&mut builder, &query.viewer)?;
    Ok(builder)
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &TeamQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("t.id", build, base.page_size, base.page, |builder| {
        let teams = objects(&builder)?;
        load_members(manager, &teams)?;
        Ok(teams)
    })
}

/// `getTeamsForQuery($query)`: all teams, not only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(manager: &EntityManager, query: &TeamQuery) -> Result<Vec<Object>, Thrown> {
    let teams = objects(&query_builder(manager, query)?)?;
    load_members(manager, &teams)?;
    Ok(teams)
}

/// The teams with these ids and their members (`TeamLoader`).
///
/// # Errors
///
/// What the database reports.
pub fn with_ids(manager: &EntityManager, ids: &[i64]) -> Result<Vec<Object>, Thrown> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("t.id", list(ids))?;
    builder
        .select(vec![Value::from("t")])?
        .from(TEAM, "t", None)?
        .and_where(vec![is_wanted.into()])?;
    let teams = objects(&builder)?;
    load_members(manager, &teams)?;
    Ok(teams)
}
