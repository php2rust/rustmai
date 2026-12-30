//! The queries of `src/Repository/*.php`.

pub mod choices;
pub mod customer;
pub mod query;
mod search;
pub mod tag;
pub mod timesheet;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

/// The ids as an array of PHP.
fn list(ids: &[i64]) -> Value {
    Value::Array(PhpArray::list(ids.iter().copied().map(Value::Int)))
}

/// The objects that a query finds.
fn objects(builder: &QueryBuilder) -> Result<Vec<Object>, Thrown> {
    let result = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    let Value::Array(objects) = result else {
        return Ok(Vec::new());
    };
    let objects = objects.values().filter_map(Value::as_object);
    Ok(objects.cloned().collect())
}
