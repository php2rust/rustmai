//! The table with what happened.

use kimai_rs::doctrine::RequestDatabase;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, php_array};

/// Adds a row.
pub(crate) fn add(
    database: &RequestDatabase,
    name: &str,
    records: &str,
    other: &str,
) -> Result<(), Thrown> {
    let sql = "INSERT INTO kimai2_ext_example (name, records, other) VALUES (?, ?, ?)";
    let row = php_array![name, records, other];
    database.execute(sql, &row).map(drop)
}

/// The newest rows.
pub(crate) fn newest(database: &RequestDatabase, limit: i64) -> Result<Vec<PhpArray>, Thrown> {
    let limit = limit.max(0);
    let sql = format!(
        "SELECT id, name, records, other FROM kimai2_ext_example ORDER BY id DESC LIMIT {limit}"
    );
    database.rows(&sql, &PhpArray::new())
}

/// The number of the rows.
pub(crate) fn count(database: &RequestDatabase) -> Result<i64, Thrown> {
    let sql = "SELECT COUNT(*) AS number FROM kimai2_ext_example";
    let rows = database.rows(sql, &PhpArray::new())?;
    let number = rows.first().and_then(|row| row.get(&Key::from("number")));
    Ok(number.map_or(0, to_int))
}

/// Deletes all rows.
pub(crate) fn clear(database: &RequestDatabase) -> Result<(), Thrown> {
    let sql = "DELETE FROM kimai2_ext_example";
    database.execute(sql, &PhpArray::new()).map(drop)
}
