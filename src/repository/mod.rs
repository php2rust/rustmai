//! The queries of `src/Repository/*.php`.

pub mod activity;
pub mod choices;
pub mod configuration;
pub mod customer;
pub mod details;
pub mod invoice;
mod loader;
pub mod project;
pub mod project_report;
pub mod query;
pub mod role;
pub mod search;
pub mod statistic;
pub mod tag;
pub mod team;
pub mod timesheet;
pub mod timesheet_statistic;
pub mod user;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

/// The ids as an array of PHP.
#[must_use]
pub fn list(ids: &[i64]) -> Value {
    Value::Array(PhpArray::list(ids.iter().copied().map(Value::Int)))
}

/// The objects that a query finds.
pub fn objects(builder: &QueryBuilder) -> Result<Vec<Object>, Thrown> {
    let result = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    let Value::Array(objects) = result else {
        return Ok(Vec::new());
    };
    let objects = objects.values().filter_map(Value::as_object);
    Ok(objects.cloned().collect())
}

/// `findByIds($ids)`: the entities with these ids. `joins` has the path and
/// the alias of each entity to load with them.
///
/// # Errors
///
/// What the database reports.
pub fn find_by_ids(
    manager: &EntityManager,
    class: &str,
    ids: &[i64],
    joins: &[(&str, &str)],
) -> Result<Vec<Object>, Thrown> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("entity.id", list(ids))?;
    builder
        .select(vec!["entity".into()])?
        .from(class, "entity", None)?
        .and_where(vec![is_wanted.into()])?;
    for &(path, alias) in joins {
        builder
            .add_select(vec![alias.into()])?
            .left_join(path, alias, None, None, None)?;
    }
    objects(&builder)
}
