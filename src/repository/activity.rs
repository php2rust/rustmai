//! `src/Repository/ActivityRepository.php`: the query of the lists with
//! activities.

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::add_permissions;
use super::query::Viewer;
use super::{details, load_teams, objects};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::ACTIVITY;
use crate::pagination::Page;

/// `getQueryBuilderForQuery($query)` for all activities of a project, without
/// the global ones: the visible ones come first.
///
/// # Errors
///
/// The query is not valid.
pub fn of_project(
    manager: &EntityManager,
    viewer: &Viewer,
    project: i64,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    let is_owner = expr.or_x(vec![expr.r#in("a.project", ":project")?.into()])?;
    builder
        .select(vec![Value::from("a")])?
        .from(ACTIVITY, "a", None)?
        .left_join("a.project", "p", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?
        .add_order_by("a.visible", Some("DESC".into()))?
        .add_order_by("a.name", Some("ASC".into()))?
        .and_where(vec![is_owner.into()])?
        .set_parameter("project", PhpArray::list([project.into()]), None);
    add_permissions(&mut builder, viewer, &["a", "p", "c"])?;
    Ok(builder)
}

/// `getPagerfantaForQuery($query)` for the activities of a project.
///
/// # Errors
///
/// What the database reports.
pub fn page_of_project(
    manager: &EntityManager,
    viewer: &Viewer,
    project: &Object,
    size: i64,
    page: i64,
) -> Result<Page, Thrown> {
    let project = id(project)?;
    let build = || of_project(manager, viewer, project);
    details::page("a.id", build, size, page, |builder| {
        let activities = objects(&builder)?;
        load_teams(manager, ACTIVITY, &activities)?;
        Ok(activities)
    })
}
