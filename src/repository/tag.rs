//! `src/Repository/TagRepository.php`.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::write;
use crate::doctrine::mapping::TAG;

/// The most tags that a select box shows (`TagsType::MAX_AMOUNT_SELECT`).
const MOST_IN_A_SELECT_BOX: i64 = 500;

/// The column of the first row, if there is one.
fn first(rows: &[PhpArray], column: &str) -> Option<Value> {
    rows.first()?.get(&Key::from(column)).cloned()
}

/// Returns whether there are more visible tags than a select box can show.
///
/// # Errors
///
/// The database does not answer.
pub fn are_many(database: &RequestDatabase) -> Result<bool, Thrown> {
    let sql = "SELECT COUNT(*) AS amount FROM kimai2_tags WHERE visible = 1";
    let rows = database.rows(sql, &php_array![])?;
    let amount = first(&rows, "amount");
    Ok(amount.is_some_and(|amount| to_int(&amount) > MOST_IN_A_SELECT_BOX))
}

/// `find($id)`, only the id.
///
/// # Errors
///
/// The database does not answer.
pub fn known_id(database: &RequestDatabase, id: &Value) -> Result<Option<Value>, Thrown> {
    let sql = "SELECT id FROM kimai2_tags WHERE id = ?";
    let rows = database.rows(sql, &php_array![id.clone()])?;
    Ok(first(&rows, "id"))
}

/// `findTagByName($name)`, only the id.
///
/// # Errors
///
/// The database does not answer.
pub fn id_by_name(database: &RequestDatabase, name: &Value) -> Result<Option<Value>, Thrown> {
    let sql = "SELECT id FROM kimai2_tags WHERE name = ?";
    let rows = database.rows(sql, &php_array![name.clone()])?;
    Ok(first(&rows, "id"))
}

/// Stores a new tag.
///
/// # Errors
///
/// The database does not take the tag.
pub fn create(database: &RequestDatabase, name: &str) -> Result<Object, Thrown> {
    let tag = construct(TAG, &[])?;
    write(&tag, "name", Value::from(name.trim()))?;
    let manager = database.manager()?;
    manager.persist(&tag)?;
    run_now(manager.flush())?;
    Ok(tag)
}
