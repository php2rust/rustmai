//! The configuration files that are part of the program, and their values as
//! PHP values.

use std::sync::LazyLock;

use php2rs_compatibility_tools::value::json::{
    JSON_HEX_AMP, JSON_HEX_APOS, JSON_HEX_QUOT, JSON_HEX_TAG,
};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, json};
use serde_json::{Map, Value as Json};

/// The levels that `json_encode()` goes down.
const DEPTH: usize = 512;

/// A JSON object that is read when it is first used.
pub type Document = LazyLock<Result<Map<String, Json>, String>>;

/// Reads a JSON object.
///
/// # Errors
///
/// The text is not a JSON object.
pub fn object(text: &str) -> Result<Map<String, Json>, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

/// `json_decode($text, true)`.
///
/// # Errors
///
/// The text is not JSON.
pub fn value(text: &str) -> Result<Value, String> {
    let json = serde_json::from_str(text).map_err(|error| error.to_string())?;
    Ok(php_value(&json))
}

/// `json_encode($value)`. A value that JSON does not have gives an empty text.
pub fn encode(value: &Value) -> String {
    let encoded = json::encode(value, 0, DEPTH).ok();
    encoded.and_then(|text| text.json).unwrap_or_default()
}

/// `json_encode($value)` for a script in a page: without the characters that
/// end the script.
pub fn script_value(value: &Value) -> Option<String> {
    let flags = JSON_HEX_TAG | JSON_HEX_APOS | JSON_HEX_QUOT | JSON_HEX_AMP;
    json::encode(value, flags, DEPTH).ok()?.json
}

/// A list of numbers as JSON.
pub fn list(numbers: &[i64]) -> String {
    Json::from(numbers).to_string()
}

/// A JSON value as `json_decode($json, true)` gives it.
pub fn php_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::Bool(*value),
        Json::Number(number) => number.as_i64().map_or_else(
            || Value::Float(number.as_f64().unwrap_or_default()),
            Value::Int,
        ),
        Json::String(text) => Value::from(text.as_str()),
        Json::Array(items) => Value::Array(PhpArray::list(items.iter().map(php_value))),
        Json::Object(map) => Value::Array(php_array(map)),
    }
}

/// A JSON object as a PHP array.
pub fn php_array(map: &Map<String, Json>) -> PhpArray {
    let mut array = PhpArray::new();
    for (name, value) in map {
        array.insert(Key::from_bytes(name.as_bytes()), php_value(value));
    }
    array
}
