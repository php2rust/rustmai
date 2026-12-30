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

/// Gives a property another value.
///
/// # Errors
///
/// The object is no entity without this property, or the value has another
/// type.
pub fn write(entity: &Object, property: &str, value: Value) -> Result<(), Thrown> {
    let object = entity
        .downcast_ref::<EntityObject>()
        .ok_or_else(|| Thrown::new("TypeError", "The object is not an entity.", 0))?;
    if object.assign(property, value)? {
        return Ok(());
    }
    let message = format!("The entity has no property \"{property}\".");
    Err(Thrown::new("LogicException", message, 0))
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

/// `getId()`; `None` for an entity that is not stored.
///
/// # Errors
///
/// See [`read`].
pub fn id_of(entity: &Object) -> Result<Option<i64>, Thrown> {
    Ok(match read(entity, "id")? {
        Value::Int(id) => Some(id),
        _ => None,
    })
}

/// `getId()` of a stored entity.
///
/// # Errors
///
/// The object is no entity, or it has no id.
pub fn id(entity: &Object) -> Result<i64, Thrown> {
    let error = || Thrown::new("LogicException", "The entity has no id.", 0);
    id_of(entity)?.ok_or_else(error)
}
