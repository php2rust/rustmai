//! The order of the rows of the page with the times of a week, with answers
//! that Kimai gave (`tests/recorded/record_quick_entry.php`).

use std::sync::LazyLock;

use kimai_rs::doctrine::Database;
use kimai_rs::doctrine::entity::write;
use kimai_rs::doctrine::mapping::{PROJECT, USER};
use kimai_rs::quick_entry::{Row, in_order};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray};
use php2rs_doctrine_orm::object::construct;
use rstest::{fixture, rstest};
use serde_json::{Value as Json, json};

use crate::DATABASE_URL;

static ORDERS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/quick_entry.json")).unwrap());

/// Declares the entities.
#[fixture]
fn database() -> Database {
    Database::new(DATABASE_URL).unwrap()
}

fn project(name: &Json) -> Option<Object> {
    let name = name.as_str()?;
    let project = construct(PROJECT, &[]).unwrap();
    write(&project, "name", name.into()).unwrap();
    Some(project)
}

/// A row for each name of a project.
fn rows(names: &Json) -> PhpArray {
    let user = construct(USER, &[]).unwrap();
    let names = names.as_array().unwrap().iter();
    let rows = names.map(|name| Row::value_of(&user, project(name), None, &[], &[], false));
    PhpArray::list(rows.map(|row| row.unwrap()))
}

fn keys(rows: &PhpArray) -> Json {
    rows.keys()
        .map(|key| match key {
            Key::Int(key) => json!(key),
            Key::Str(key) => json!(key.to_string()),
        })
        .collect()
}

/// The order changes when the rows have it already, because the comparison
/// never tells that two rows are equal.
#[rstest]
fn order_of_the_rows(database: Database) {
    let _database = database;
    let recorded = ORDERS.as_array().unwrap();
    let actual: Vec<_> = recorded
        .iter()
        .map(|entry| {
            let first = in_order(&rows(&entry["names"])).unwrap();
            let again = in_order(&first).unwrap();
            json!({"names": entry["names"], "first": keys(&first), "again": keys(&again)})
        })
        .collect();
    assert_eq!(*recorded, actual);
}
