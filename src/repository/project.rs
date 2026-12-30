//! `src/Repository/ProjectRepository.php`: the query of the lists with
//! projects.

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::{BOOLEAN, add_period, add_project_permissions};
use super::query::{ProjectQuery, Viewer};
use super::search::{self, MetaFields, add_search_term};
use super::{details, list, load_teams, objects};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{
    ACTIVITY, PROJECT, PROJECT_COMMENT, PROJECT_META, PROJECT_RATE, TIMESHEET,
};
use crate::pagination::Page;

/// Where a search looks.
const SEARCH: search::Configuration = search::Configuration {
    fields: &["p.name", "p.comment", "p.orderNumber", "p.number"],
    meta: Some(MetaFields {
        class: PROJECT_META,
        property: "meta",
        owner: "project",
    }),
};

/// The projects `p`, with their customers `c` for the conditions.
pub(super) fn projects(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("p")])?
        .from(PROJECT, "p", None)?
        .left_join("p.customer", "c", None, None, None)?;
    Ok(builder)
}

/// Loads the projects with their customers and teams (`ProjectLoader`).
pub(super) fn load(
    manager: &EntityManager,
    mut builder: QueryBuilder,
) -> Result<Vec<Object>, Thrown> {
    builder.add_select(vec![Value::from("c")])?;
    let projects = objects(&builder)?;
    load_teams(manager, PROJECT, &projects)?;
    Ok(projects)
}

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid.
pub fn query_builder(
    manager: &EntityManager,
    query: &ProjectQuery,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = projects(manager)?;
    let expr = builder.expr();
    let column = match query.base.order_by.as_str() {
        "customer" => "c.name".to_owned(),
        "project_start" => "p.start".to_owned(),
        "project_end" => "p.end".to_owned(),
        column => format!("p.{column}"),
    };
    let order = query.base.order.keyword();
    builder.add_order_by(column, Some(order.into()))?;
    if let Some(is_visible) = query.visibility.condition() {
        // Also a hidden project needs a visible customer.
        builder
            .and_where(vec![expr.eq("p.visible", ":visible").into()])?
            .and_where(vec![expr.eq("c.visible", ":customer_visible").into()])?
            .set_parameter("visible", is_visible, Some(BOOLEAN.into()))
            .set_parameter("customer_visible", true, Some(BOOLEAN.into()));
    }
    if !query.customers.is_empty() {
        builder
            .and_where(vec![expr.r#in("p.customer", ":customer")?.into()])?
            .set_parameter("customer", list(&query.customers), None);
    }
    if let Some(is_global) = query.global_activities {
        let condition = expr.eq("p.globalActivities", ":globalActivities");
        builder.and_where(vec![condition.into()])?.set_parameter(
            "globalActivities",
            is_global,
            Some(BOOLEAN.into()),
        );
    }
    let period = expr.and_x(Vec::new())?;
    let (start, end) = (query.start.as_ref(), query.end.as_ref());
    add_period(&mut builder, &period, start, end)?;
    if period.count() > 0 {
        builder.and_where(vec![period.into()])?;
    }
    add_project_permissions(&mut builder, &query.viewer)?;
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// `countProjectsForQuery($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn count_for_query(manager: &EntityManager, query: &ProjectQuery) -> Result<i64, Thrown> {
    details::count_distinct("p.id", query_builder(manager, query)?)
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &ProjectQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("p.id", build, base.page_size, base.page, |builder| {
        load(manager, builder)
    })
}

/// `getProjectsForQuery($query)`: all projects, not only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(manager: &EntityManager, query: &ProjectQuery) -> Result<Vec<Object>, Thrown> {
    load(manager, query_builder(manager, query)?)
}

/// `getQueryBuilderForQuery($query)` for all projects of a customer: the
/// visible ones come first.
///
/// # Errors
///
/// The query is not valid.
pub fn of_customer(
    manager: &EntityManager,
    viewer: &Viewer,
    customer: i64,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = projects(manager)?;
    let is_owner = builder.expr().r#in("p.customer", ":customer")?;
    builder
        .add_order_by("p.visible", Some("DESC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?
        .and_where(vec![is_owner.into()])?
        .set_parameter("customer", PhpArray::list([customer.into()]), None);
    add_project_permissions(&mut builder, viewer)?;
    Ok(builder)
}

/// `getPagerfantaForQuery($query)` for the projects of a customer.
///
/// # Errors
///
/// What the database reports.
pub fn page_of_customer(
    manager: &EntityManager,
    viewer: &Viewer,
    customer: &Object,
    size: i64,
    page: i64,
) -> Result<Page, Thrown> {
    let customer = id(customer)?;
    let build = || of_customer(manager, viewer, customer);
    details::page("p.id", build, size, page, |builder| load(manager, builder))
}

/// `countProject()`.
///
/// # Errors
///
/// What the database reports.
pub fn count(manager: &EntityManager) -> Result<i64, Thrown> {
    details::count(manager, PROJECT)
}

/// The ids of the projects that have a number.
///
/// # Errors
///
/// What the database reports.
pub fn ids_with_number(manager: &EntityManager, number: &str) -> Result<Vec<i64>, Thrown> {
    details::ids_with_number(manager, PROJECT, number)
}

/// `deleteProject($delete, $replace)`.
///
/// # Errors
///
/// What the database reports.
pub fn delete(
    manager: &EntityManager,
    project: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    details::delete(manager, project, || {
        let Some(replacement) = replacement else {
            return Ok(());
        };
        for class in [TIMESHEET, ACTIVITY] {
            details::move_to(manager, class, "project", project, replacement)?;
        }
        Ok(())
    })
}

/// `getComments($project)`: the pinned comments come first.
///
/// # Errors
///
/// What the database reports.
pub fn comments(manager: &EntityManager, project: &Object) -> Result<Vec<Object>, Thrown> {
    details::comments(manager, PROJECT_COMMENT, "project", project)
}

/// `ProjectRateRepository::getRatesForProject($project)`.
///
/// # Errors
///
/// What the database reports.
pub fn rates(manager: &EntityManager, project: &Object) -> Result<Vec<Object>, Thrown> {
    details::rates(manager, PROJECT_RATE, "project", project)
}

/// `TeamRepository::getTeamsForQuery($query)` for one project, with the
/// members of the teams.
///
/// # Errors
///
/// What the database reports.
pub fn teams(manager: &EntityManager, project: &Object) -> Result<Vec<Object>, Thrown> {
    details::teams(manager, "projects", project)
}
