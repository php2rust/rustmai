//! The queries of `src/Repository/*.php`.

pub mod choices;
pub mod query;
mod search;
pub mod tag;
pub mod timesheet;

use php2rs_compatibility_tools::value::{PhpArray, Value};

/// The ids as an array of PHP.
fn list(ids: &[i64]) -> Value {
    Value::Array(PhpArray::list(ids.iter().copied().map(Value::Int)))
}
