//! `src/Repository/ProjectRepository.php`: the query of the lists with
//! projects.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::add_permissions;
use super::query::Viewer;
use super::{load_teams, objects};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::PROJECT;
use crate::pagination::{Page, Pagination};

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
    let mut builder = manager.create_query_builder();
    let is_owner = builder.expr().r#in("p.customer", ":customer")?;
    builder
        .select(vec![Value::from("p")])?
        .from(PROJECT, "p", None)?
        .left_join("p.customer", "c", None, None, None)?
        .add_order_by("p.visible", Some("DESC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?
        .and_where(vec![is_owner.into()])?
        .set_parameter("customer", PhpArray::list([customer.into()]), None);
    // Kimai has another order for a user without a team.
    let entities = if viewer.teams.is_empty() {
        ["c", "p"]
    } else {
        ["p", "c"]
    };
    add_permissions(&mut builder, viewer, &entities)?;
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
    let mut counter = of_customer(manager, viewer, customer)?;
    counter.reset_dql_part("orderBy");
    let count = counter.expr().count_distinct(&["p.id".into()])?;
    counter.select(vec![count.into()])?;
    let count = run_now(counter.get_query()?.get_single_scalar_result())?;

    let pagination = Pagination::new(to_int(&count), size, page);
    let mut builder = of_customer(manager, viewer, customer)?;
    builder
        .set_first_result(Some(pagination.offset()))
        .set_max_results(Some(size))?;
    let projects = objects(&builder)?;
    load_teams(manager, PROJECT, &projects)?;
    Ok(Page {
        pagination,
        records: projects,
    })
}
