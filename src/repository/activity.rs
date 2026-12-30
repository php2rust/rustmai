//! `src/Repository/ActivityRepository.php`: the query of the lists with
//! activities.

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::expr::Andx;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::{BOOLEAN, add_permissions, includes_global};
use super::query::{ActivityQuery, Viewer};
use super::search::{self, MetaFields, add_search_term};
use super::{details, list, load_teams, objects};
use crate::doctrine::entity::{id, read, related};
use crate::doctrine::mapping::{ACTIVITY, ACTIVITY_META, ACTIVITY_RATE, TIMESHEET};
use crate::pagination::Page;
use crate::repository::choices::{self, ActivityScope};

/// Where a search looks.
const SEARCH: search::Configuration = search::Configuration {
    fields: &["a.name", "a.comment", "a.number"],
    meta: Some(MetaFields {
        class: ACTIVITY_META,
        property: "meta",
        owner: "activity",
    }),
};

/// The activities `a`, with their projects `p` and customers `c` for the
/// conditions.
fn activities(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("a")])?
        .from(ACTIVITY, "a", None)?
        .left_join("a.project", "p", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?;
    Ok(builder)
}

/// Loads the activities with their projects, customers and teams
/// (`ActivityLoader`).
fn load(manager: &EntityManager, mut builder: QueryBuilder) -> Result<Vec<Object>, Thrown> {
    builder.add_select(vec![Value::from("p"), Value::from("c")])?;
    let activities = objects(&builder)?;
    load_teams(manager, ACTIVITY, &activities)?;
    Ok(activities)
}

/// The condition for visible or hidden activities. The project and the
/// customer of an activity must be visible for both.
fn add_visibility(
    builder: &mut QueryBuilder,
    conditions: &Andx,
    query: &ActivityQuery,
) -> Result<(), Thrown> {
    let Some(is_visible) = query.visibility.condition() else {
        return Ok(());
    };
    let expr = builder.expr();
    conditions.add(expr.eq("a.visible", ":visible"))?;
    if !query.globals_only {
        let owners = expr.and_x(vec![
            expr.eq("p.visible", ":is_visible").into(),
            expr.eq("c.visible", ":is_visible").into(),
        ])?;
        let is_global = expr.is_null("a.project");
        conditions.add(expr.or_x(vec![is_global.into(), owners.into()])?)?;
        builder.set_parameter("is_visible", true, Some(BOOLEAN.into()));
    }
    builder.set_parameter("visible", is_visible, Some(BOOLEAN.into()));
    Ok(())
}

/// The condition for the activities of some projects or customers, or for
/// those without a project.
fn add_owners(
    manager: &EntityManager,
    builder: &mut QueryBuilder,
    conditions: &Andx,
    query: &ActivityQuery,
) -> Result<(), Thrown> {
    let expr = builder.expr();
    let is_global = expr.is_null("a.project");
    if query.globals_only {
        conditions.add(is_global)?;
    } else if !query.projects.is_empty() {
        let of_projects = expr.or_x(vec![expr.r#in("a.project", ":project")?.into()])?;
        if includes_global(manager, &query.projects)? {
            of_projects.add(is_global)?;
        }
        conditions.add(of_projects)?;
        builder.set_parameter("project", list(&query.projects), None);
    } else if !query.customers.is_empty() {
        conditions.add(expr.r#in("p.customer", ":customer")?)?;
        builder.set_parameter("customer", list(&query.customers), None);
    }
    Ok(())
}

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid, or the database does not answer.
pub fn query_builder(
    manager: &EntityManager,
    query: &ActivityQuery,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = activities(manager)?;
    let column = match query.base.order_by.as_str() {
        "project" => "p.name".to_owned(),
        "customer" => "c.name".to_owned(),
        column => format!("a.{column}"),
    };
    let order = query.base.order.keyword();
    builder.add_order_by(column, Some(order.into()))?;

    let conditions = builder.expr().and_x(Vec::new())?;
    add_visibility(&mut builder, &conditions, query)?;
    add_owners(manager, &mut builder, &conditions, query)?;
    if conditions.count() > 0 {
        builder.and_where(vec![conditions.into()])?;
    }
    let entities: &[&str] = if query.globals_only {
        &["a"]
    } else {
        &["a", "p", "c"]
    };
    add_permissions(&mut builder, &query.viewer, entities)?;
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// `countActivitiesForQuery($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn count_for_query(manager: &EntityManager, query: &ActivityQuery) -> Result<i64, Thrown> {
    details::count_distinct("a.id", query_builder(manager, query)?)
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &ActivityQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("a.id", build, base.page_size, base.page, |builder| {
        load(manager, builder)
    })
}

/// `getActivitiesForQuery($query)`: all activities, not only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(manager: &EntityManager, query: &ActivityQuery) -> Result<Vec<Object>, Thrown> {
    load(manager, query_builder(manager, query)?)
}

/// The activities of a project, without the global ones.
fn only_of(manager: &EntityManager, project: i64) -> Result<QueryBuilder, Thrown> {
    let mut builder = activities(manager)?;
    let expr = builder.expr();
    let is_owner = expr.or_x(vec![expr.r#in("a.project", ":project")?.into()])?;
    builder.and_where(vec![is_owner.into()])?.set_parameter(
        "project",
        PhpArray::list([project.into()]),
        None,
    );
    Ok(builder)
}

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
    let mut builder = only_of(manager, project)?;
    builder
        .add_order_by("a.visible", Some("DESC".into()))?
        .add_order_by("a.name", Some("ASC".into()))?;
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
    details::page("a.id", build, size, page, |builder| load(manager, builder))
}

/// `getActivitiesForQuery($query)` without a user: each activity of a
/// project, also those that the user cannot see.
///
/// # Errors
///
/// What the database reports.
pub fn all_of_project(manager: &EntityManager, project: &Object) -> Result<Vec<Object>, Thrown> {
    let mut builder = only_of(manager, id(project)?)?;
    builder.add_order_by("a.name", Some("ASC".into()))?;
    load(manager, builder)
}

/// The activities that can replace a deleted one: those of its project and the
/// global ones, or only the global ones.
///
/// # Errors
///
/// The query is not valid.
pub fn replacements(
    manager: &EntityManager,
    viewer: &Viewer,
    deleted: &Object,
) -> Result<QueryBuilder, Thrown> {
    let ignored = Some(id(deleted)?);
    let Some(project) = related(deleted, "project")? else {
        return choices::activities(manager, viewer, &[], ActivityScope::Global, ignored);
    };
    let scope = ActivityScope::Projects {
        ids: &[id(&project)?],
        includes_global: read(&project, "globalActivities")?.is_truthy(),
    };
    choices::activities(manager, viewer, &[], scope, ignored)
}

/// `countActivity()`.
///
/// # Errors
///
/// What the database reports.
pub fn count(manager: &EntityManager) -> Result<i64, Thrown> {
    details::count(manager, ACTIVITY)
}

/// The ids of the activities that have a number.
///
/// # Errors
///
/// What the database reports.
pub fn ids_with_number(manager: &EntityManager, number: &str) -> Result<Vec<i64>, Thrown> {
    details::ids_with_number(manager, ACTIVITY, number)
}

/// `deleteActivity($delete, $replace)`.
///
/// # Errors
///
/// What the database reports.
pub fn delete(
    manager: &EntityManager,
    activity: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    details::delete(manager, activity, || match replacement {
        Some(replacement) => {
            details::move_to(manager, TIMESHEET, "activity", activity, replacement)
        }
        None => Ok(()),
    })
}

/// `ActivityRateRepository::getRatesForActivity($activity)`.
///
/// # Errors
///
/// What the database reports.
pub fn rates(manager: &EntityManager, activity: &Object) -> Result<Vec<Object>, Thrown> {
    details::rates(manager, ACTIVITY_RATE, "activity", activity)
}

/// `TeamRepository::getTeamsForQuery($query)` for one activity, with the
/// members of the teams.
///
/// # Errors
///
/// What the database reports.
pub fn teams(manager: &EntityManager, activity: &Object) -> Result<Vec<Object>, Thrown> {
    details::teams(manager, "activities", activity)
}
