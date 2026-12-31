//! `Mcp/SchemaValidator.php`: checks the arguments of a tool with the schema
//! that the agent sees. It knows the part of JSON Schema that `tools.json`
//! uses.

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::server::{INVALID_PARAMS, RpcError, given};

fn array<'a>(definition: &'a PhpArray, name: &str) -> Option<&'a PhpArray> {
    given(definition, name).and_then(Value::as_array)
}

fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// `matchesAnyType($value, [$type])`.
fn is_of(value: &Value, kind: &str) -> bool {
    match (kind, value) {
        ("string", Value::String(_))
        | ("integer" | "number", Value::Int(_))
        | ("number", Value::Float(_))
        | ("boolean", Value::Bool(_)) => true,
        ("array", Value::Array(items)) => items.is_list(),
        ("object", Value::Array(items)) => !items.is_list(),
        ("string" | "integer" | "number" | "boolean" | "array" | "object", _) => false,
        _ => true,
    }
}

/// `validateValue($toolName, $path, $value, $definition)`: the first error.
fn check_value(path: &str, value: &Value, definition: &PhpArray) -> Result<(), String> {
    let kinds: Vec<_> = match given(definition, "type") {
        Some(Value::Array(kinds)) => kinds.values().map(text).collect(),
        Some(kind) => vec![text(kind)],
        None => vec![],
    };
    if !kinds.is_empty() && !kinds.iter().any(|kind| is_of(value, kind)) {
        let (kinds, found) = (kinds.join("|"), value.debug_type());
        return Err(format!(
            "argument \"{path}\" must be of type {kinds}, got {found}"
        ));
    }
    if let Some(allowed) = array(definition, "enum") {
        let allowed: Vec<_> = allowed.values().map(text).collect();
        if !allowed.contains(&text(value)) {
            let allowed = allowed.join(", ");
            return Err(format!("argument \"{path}\" must be one of: {allowed}"));
        }
    }
    if let (Value::Array(values), Some(items)) = (value, array(definition, "items")) {
        for (index, item) in values.values().enumerate() {
            check_value(&format!("{path}[{index}]"), item, items)?;
        }
    }
    Ok(())
}

fn check(schema: &PhpArray, arguments: &PhpArray) -> Result<(), String> {
    let required = array(schema, "required").into_iter();
    for name in required.flat_map(PhpArray::values).map(text) {
        if given(arguments, &name).is_none() {
            return Err(format!("missing required argument \"{name}\""));
        }
    }
    let properties = array(schema, "properties");
    for (name, value) in arguments.iter() {
        let path = text(&Value::from(name.clone()));
        let definition = properties.and_then(|properties| properties.get(name));
        let Some(definition) = definition.and_then(Value::as_array) else {
            return Err(format!("unknown argument \"{path}\""));
        };
        if !matches!(value, Value::Null) {
            check_value(&path, value, definition)?;
        }
    }
    Ok(())
}

/// `validate($schema, $arguments, $toolName)`.
///
/// # Errors
///
/// The first argument that is wrong.
pub(crate) fn validate(tool: &PhpArray, arguments: &PhpArray) -> Result<(), RpcError> {
    let schema = tool.get(&Key::from("inputSchema"));
    let Some(schema) = schema.and_then(Value::as_array) else {
        return Ok(());
    };
    check(schema, arguments).map_err(|error| {
        let name = given(tool, "name").map_or_default(text);
        RpcError::new(INVALID_PARAMS, format!("Tool \"{name}\": {error}"))
    })
}
