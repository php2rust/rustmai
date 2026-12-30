//! The mapping of the entities (`src/doctrine/mapping`).

use std::collections::BTreeMap;
use std::sync::Arc;

use kimai_rs::doctrine::Database;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::exec::SqlStatements;
use rstest::{fixture, rstest};
use serde_json::json;

use crate::{DATABASE_URL, ENTITIES};

#[fixture]
fn manager() -> Arc<EntityManager> {
    let database = Database::new(DATABASE_URL).unwrap();
    database.entity_manager().unwrap()
}

/// The columns, their order and the owning associations. `Customer` has one
/// column less, because the invoice templates are not ported.
#[rstest]
fn select(
    manager: Arc<EntityManager>,
    #[values(
        "User",
        "UserPreference",
        "Timesheet",
        "TimesheetMeta",
        "Project",
        "ProjectMeta",
        "Activity",
        "ActivityMeta",
        "Customer",
        "CustomerMeta",
        "Tag",
        "Team",
        "TeamMember"
    )]
    entity: &str,
) {
    let query = manager.create_query(&format!("SELECT e FROM App\\Entity\\{entity} e"));
    let sql = query.get_sql().unwrap();
    let recorded = ENTITIES["entities"][entity]["sql"].as_str().unwrap();
    let recorded = recorded.replace(", k0_.invoice_template_id AS invoice_template_id_32", "");
    assert_eq!(SqlStatements::One(recorded), sql);
}

/// The column, the type, `null` and the length of each field.
#[rstest]
fn fields(
    manager: Arc<EntityManager>,
    #[values(
        "User",
        "UserPreference",
        "Timesheet",
        "TimesheetMeta",
        "Project",
        "ProjectMeta",
        "Activity",
        "ActivityMeta",
        "Customer",
        "CustomerMeta",
        "Tag",
        "Team",
        "TeamMember"
    )]
    entity: &str,
) {
    let metadata = manager.get_class_metadata(&format!("App\\Entity\\{entity}"));
    let metadata = metadata.unwrap();
    let metadata = metadata.read();
    let fields: BTreeMap<String, String> = metadata
        .get_field_names()
        .into_iter()
        .map(|name| {
            let mapping = metadata.get_field_mapping(&name).unwrap();
            let is_nullable = mapping.nullable.unwrap_or(false);
            let null = if is_nullable { " null" } else { "" };
            let length = mapping.length.map_or_default(|length| format!(" {length}"));
            let text = format!("{} {}{null}{length}", mapping.column_name, mapping.r#type);
            (name, text)
        })
        .collect();
    assert_eq!(ENTITIES["entities"][entity]["fields"], json!(fields));
}
