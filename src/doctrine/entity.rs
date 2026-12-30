//! Reads the properties of entities.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::EntityObject;

/// The value of a property. An entity that is not loaded yet is loaded.
///
/// # Errors
///
/// The object is no entity, or the database does not answer.
pub fn read(entity: &Object, property: &str) -> Result<Value, Thrown> {
    let object = entity
        .downcast_ref::<EntityObject>()
        .ok_or_else(|| Thrown::new("TypeError", "The object is not an entity.", 0))?;
    Ok(object.read(property)?.unwrap_or(Value::Null))
}

/// `(string) $value`, or `None` for `null`.
pub fn text(value: &Value) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let text = value.to_php_string()?;
    Some(text.to_string_lossy().into_owned())
}

/// A property as text; `null` is an empty text.
///
/// # Errors
///
/// See [`read`].
pub fn read_text(entity: &Object, property: &str) -> Result<String, Thrown> {
    Ok(text(&read(entity, property)?).unwrap_or_default())
}

/// The entity that a property names, if there is one.
///
/// # Errors
///
/// See [`read`].
pub fn related(entity: &Object, property: &str) -> Result<Option<Object>, Thrown> {
    Ok(match read(entity, property)? {
        Value::Object(related) => Some(related),
        _ => None,
    })
}

/// `getId()`.
///
/// # Errors
///
/// The object is no entity, or it has no id.
pub fn id(entity: &Object) -> Result<i64, Thrown> {
    match read(entity, "id")? {
        Value::Int(id) => Ok(id),
        _ => Err(Thrown::new("LogicException", "The entity has no id.", 0)),
    }
}
