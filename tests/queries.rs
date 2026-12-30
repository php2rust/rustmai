//! Compares the DQL of the port with that of Kimai (`record_entities.php`).

use std::sync::Arc;

use kimai_rs::doctrine::Database;
use kimai_rs::repository::query::{Team, Viewer};
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use rstest::fixture;
use serde_json::{Map, Value as Json, json};

use crate::DATABASE_URL;

/// The user 2, who is in no team.
#[fixture]
pub fn viewer() -> Viewer {
    Viewer {
        id: 2,
        sees_all_data: false,
        teams: Vec::new(),
    }
}

/// The user 2, who is a member of two teams.
#[fixture]
pub fn member(viewer: Viewer) -> Viewer {
    let team = |id, members: &[i64]| Team {
        id,
        is_led: false,
        members: members.into(),
    };
    Viewer {
        teams: vec![team(10, &[3, 2]), team(11, &[2])],
        ..viewer
    }
}

fn plain(value: &Value) -> Json {
    match value {
        Value::Int(value) => json!(value),
        Value::Bool(value) => json!(value),
        Value::Array(items) => items.values().map(plain).collect(),
        Value::Object(_) => json!(date(value)),
        _ => json!(value.to_php_string().unwrap().to_string_lossy()),
    }
}

fn date(value: &Value) -> String {
    date_of(value).unwrap().format("Y-m-d\\TH:i:sP")
}

pub fn manager() -> Arc<EntityManager> {
    let database = Database::new(DATABASE_URL).unwrap();
    database.entity_manager().unwrap()
}

/// Compares the DQL and the parameters with those of Kimai.
#[track_caller]
pub fn assert_recorded(recorded: &Json, builder: &QueryBuilder) {
    let parameters: Map<String, Json> = builder
        .get_parameters()
        .iter()
        .map(|parameter| {
            (
                parameter.get_name().to_owned(),
                plain(parameter.get_value()),
            )
        })
        .collect();
    let actual = json!({"dql": builder.get_dql().unwrap(), "parameters": parameters});
    assert_eq!(*recorded, actual);
}
