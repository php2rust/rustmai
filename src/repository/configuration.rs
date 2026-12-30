//! `src/Repository/ConfigurationRepository.php`: the changed settings.

use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

use crate::doctrine::entity::write;
use crate::doctrine::mapping::CONFIGURATION;

/// `setValue($value)`: each value is stored as a text.
fn stored(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::Bool(false) => "0".into(),
        value => value.to_php_string().map_or(Value::Null, Value::String),
    }
}

/// `saveSystemConfiguration($model)`: stores the settings with these names.
/// A stored setting without a value is removed, so that its default is used.
///
/// # Errors
///
/// What the database reports.
pub fn save(manager: &EntityManager, settings: &[(&str, Value)]) -> Result<(), Thrown> {
    let repository = manager.get_repository(CONFIGURATION)?;
    for (name, value) in settings {
        let known = run_now(repository.find_one_by(&php_array!["name" => *name], None))?;
        let entity = match known {
            Some(entity) if value.is_null() => {
                run_now(manager.remove(&entity))?;
                continue;
            }
            Some(entity) => entity,
            None => {
                let entity = construct(CONFIGURATION, &[])?;
                write(&entity, "name", (*name).into())?;
                entity
            }
        };
        write(&entity, "value", stored(value))?;
        manager.persist(&entity)?;
    }
    run_now(manager.flush())
}
