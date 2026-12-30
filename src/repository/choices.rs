//! `getQueryBuilderForFormType()` of the repositories: the customers,
//! projects, activities and tags that a user can select in a form.

use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::expr::Andx;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::list;
use super::query::Viewer;
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG};

/// The type of a parameter that is `true` or `false`.
const BOOLEAN: &str = "boolean";

/// `getPermissionCriteria()`: each of these entities has no team, or a team
/// of the user. The names are the aliases in the query.
fn add_permissions(
    builder: &mut QueryBuilder,
    viewer: &Viewer,
    entities: &[&str],
) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let expr = builder.expr();
    let permissions = expr.and_x(Vec::new())?;
    for entity in entities {
        let has_no_team = format!("SIZE({entity}.teams) = 0");
        if viewer.teams.is_empty() {
            permissions.add(has_no_team)?;
        } else {
            let is_member = expr.is_member_of(":teams", &format!("{entity}.teams"));
            permissions.add(expr.or_x(vec![has_no_team.into(), is_member.into()])?)?;
        }
    }
    if !viewer.teams.is_empty() {
        let teams: Vec<i64> = viewer.teams.iter().map(|team| team.id).collect();
        builder.set_parameter("teams", list(&teams), None);
    }
    builder.and_where(vec![permissions.into()])?;
    Ok(())
}

/// The usual condition, or one of the selected entities. A selected entity
/// can be hidden, but the user must have the permission for it.
fn add_selected(
    builder: &mut QueryBuilder,
    main: Andx,
    alias: &str,
    name: &str,
    selected: &[i64],
) -> Result<(), Thrown> {
    let expr = builder.expr();
    let either = expr.or_x(Vec::new())?;
    if !selected.is_empty() {
        either.add(expr.r#in(&format!("{alias}.id"), format!(":{name}"))?)?;
        builder.set_parameter(name, list(selected), None);
    }
    either.add(main)?;
    builder.and_where(vec![either.into()])?;
    Ok(())
}

/// The customers for this user.
///
/// # Errors
///
/// The query is not valid.
pub fn customers(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("c")])?
        .from(CUSTOMER, "c", None)?
        .order_by("c.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    let main = expr.and_x(vec![expr.eq("c.visible", ":visible").into()])?;
    add_selected(&mut builder, main, "c", "customer", selected)?;
    add_permissions(&mut builder, viewer, &["c"])?;
    Ok(builder)
}

/// The projects of these customers, or of all, for each date.
///
/// # Errors
///
/// The query is not valid.
pub fn projects(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
    customers: &[i64],
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("p")])?
        .from(PROJECT, "p", None)?
        .left_join("p.customer", "c", None, None, None)?
        .add_order_by("c.name", Some("ASC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()))
        .set_parameter("customer_visible", true, Some(BOOLEAN.into()));
    let main = expr.and_x(vec![
        expr.eq("p.visible", ":visible").into(),
        expr.eq("c.visible", ":customer_visible").into(),
    ])?;
    if !customers.is_empty() {
        main.add(expr.r#in("p.customer", ":customer")?)?;
        builder.set_parameter("customer", list(customers), None);
    }
    add_selected(&mut builder, main, "p", "project", selected)?;
    // Kimai has another order for a user without a team.
    let entities = if viewer.teams.is_empty() {
        ["c", "p"]
    } else {
        ["p", "c"]
    };
    add_permissions(&mut builder, viewer, &entities)?;
    Ok(builder)
}

/// Whose activities a form shows.
#[derive(Debug, Clone, Copy)]
pub enum ActivityScope<'a> {
    /// Only the activities that have no project.
    Global,
    /// The activities of these projects.
    Projects {
        ids: &'a [i64],
        /// Also the activities that have no project. One project can refuse
        /// them (`isGlobalActivities()`).
        includes_global: bool,
    },
}

/// The activities for this user.
///
/// # Errors
///
/// The query is not valid.
pub fn activities(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
    scope: ActivityScope<'_>,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("a")])?
        .from(ACTIVITY, "a", None)?
        .add_order_by("a.project", Some("DESC".into()))?
        .add_order_by("a.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    let is_global = || Value::from(expr.is_null("a.project"));
    // A selected activity can have a project, whose teams count too.
    let has_project = matches!(scope, ActivityScope::Projects { .. }) || !selected.is_empty();
    if has_project {
        builder
            .add_select(vec![Value::from("p")])?
            .add_select(vec![Value::from("c")])?
            .left_join("a.project", "p", None, None, None)?
            .left_join("p.customer", "c", None, None, None)?;
    }

    let main = expr.and_x(vec![expr.eq("a.visible", ":visible").into()])?;
    match scope {
        ActivityScope::Global => {
            main.add(is_global())?;
        }
        ActivityScope::Projects {
            ids,
            includes_global,
        } => {
            let is_visible = expr.and_x(vec![
                expr.eq("p.visible", ":is_visible").into(),
                expr.eq("c.visible", ":is_visible").into(),
            ])?;
            main.add(expr.or_x(vec![is_global(), is_visible.into()])?)?;
            let of_projects = expr.or_x(vec![expr.r#in("a.project", ":project")?.into()])?;
            if includes_global {
                of_projects.add(is_global())?;
            }
            main.add(of_projects)?;
            builder
                .set_parameter("is_visible", true, Some(BOOLEAN.into()))
                .set_parameter("project", list(ids), None);
        }
    }
    add_selected(&mut builder, main, "a", "activity", selected)?;
    let entities: &[&str] = if has_project {
        &["a", "p", "c"]
    } else {
        &["a"]
    };
    add_permissions(&mut builder, viewer, entities)?;
    Ok(builder)
}

/// The tags, which are the same for each user.
///
/// # Errors
///
/// The query is not valid.
pub fn tags(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("tag")])?
        .from(TAG, "tag", None)?
        .order_by("tag.name", Some("ASC".into()))?
        .and_where(vec![expr.eq("tag.visible", ":visible").into()])?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    Ok(builder)
}
