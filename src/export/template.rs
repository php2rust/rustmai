//! `src/Entity/ExportTemplate.php`: the format of a file that an
//! administrator makes for all users.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::{method, register_method, void_method};

use crate::doctrine::entity::{read, text, write};
use crate::doctrine::mapping::EXPORT_TEMPLATE;
use crate::doctrine::methods::{argument_error, getter, setter};

/// The options that are a text or `null`: the getter, the setter and the
/// name in the column `options`.
const TEXTS: [(&str, &str, &str); 3] = [
    ("getName", "setName", "name"),
    ("getPageSize", "setPageSize", "pageSize"),
    ("getFont", "setFont", "font"),
];
/// The option with the columns of the summary, with a comma between them.
const SUMMARY: &str = "summary_columns";
/// The option that lets each user have the format.
const USER_ACCESS: &str = "user_access";

/// `getOption($key, null)`.
fn option(template: &Object, name: &str) -> Result<Value, Thrown> {
    let options = read(template, "options")?;
    let options = options.as_array();
    let value = options.and_then(|options| options.get(&Key::from(name)).cloned());
    Ok(value.unwrap_or_default())
}

/// An option that is a text; `null` for all other values.
fn text_option(template: &Object, name: &str) -> Result<Value, Thrown> {
    let value = option(template, name)?;
    Ok(match value {
        Value::String(_) => value,
        _ => Value::Null,
    })
}

/// `setOption($key, $value)`: `null` removes the option.
fn set_option(template: &Object, name: &str, value: Value) -> Result<(), Thrown> {
    let mut options = match read(template, "options")? {
        Value::Array(options) => options,
        _ => PhpArray::new(),
    };
    if value.is_null() {
        options.remove(&Key::from(name));
    } else {
        options.insert(name, value);
    }
    write(template, "options", Value::Array(options))
}

/// The text of an argument that cannot be `null`.
fn required_text(value: &Value, method: &str, parameter: &str) -> Result<String, Thrown> {
    let refused = || argument_error(EXPORT_TEMPLATE, method, parameter, "string", "null");
    text(value).ok_or_else(refused)
}

/// `setSeparator($separator)`.
fn set_separator(template: &Object, value: &Value) -> Result<(), Thrown> {
    let separator = required_text(value, "setSeparator", "separator")?;
    if !matches!(separator.as_str(), "," | ";") {
        let message = "Invalid separator, comma and semicolon are allowed.";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    set_option(template, "separator", separator.into())
}

/// `setOrientation($orientation)`.
fn set_orientation(template: &Object, value: &Value) -> Result<(), Thrown> {
    let orientation = text(value).map(|text| text.to_ascii_lowercase());
    if !matches!(
        orientation.as_deref(),
        None | Some("landscape" | "portrait")
    ) {
        let message = "Invalid orientation. Allowed values are \"landscape\" and \"portrait\".";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    let orientation = orientation.map_or(Value::Null, Value::from);
    set_option(template, "orientation", orientation)
}

/// `setSummaryColumns($columns)`.
fn set_summary_columns(template: &Object, columns: &Value) -> Result<(), Thrown> {
    let names = match columns {
        Value::Array(columns) => columns.values().filter_map(text).collect(),
        _ => Vec::new(),
    };
    let names = if names.is_empty() {
        Value::Null
    } else {
        names.join(",").into()
    };
    set_option(template, SUMMARY, names)
}

/// `getSummaryColumns()`.
fn summary_columns(template: &Object) -> Result<Value, Thrown> {
    let names = text(&text_option(template, SUMMARY)?);
    let names = names.as_deref().map(|names| names.split(','));
    let names = names.into_iter().flatten().map(Value::from);
    Ok(Value::Array(PhpArray::list(names)))
}

/// Declares the methods of the columns.
fn register_columns() {
    for (name, property) in [
        ("getId", "id"),
        ("getTitle", "title"),
        ("getRenderer", "renderer"),
        ("getLanguage", "language"),
        ("getColumns", "columns"),
        ("getOptions", "options"),
    ] {
        getter(EXPORT_TEMPLATE, name, property);
    }
    let is_new = method(|this, _| Ok(read(this, "id")?.is_null().into()));
    register_method(EXPORT_TEMPLATE, "isNew", is_new);
    setter(EXPORT_TEMPLATE, "setTitle", "title");
    setter(EXPORT_TEMPLATE, "setLanguage", "language");
    let set_renderer = void_method(|this, call| {
        let renderer = required_text(&call.argument(0), "setRenderer", "renderer")?;
        write(this, "renderer", renderer.into())
    });
    register_method(EXPORT_TEMPLATE, "setRenderer", set_renderer);
    for (name, property) in [("setColumns", "columns"), ("setOptions", "options")] {
        let body = void_method(move |this, call| {
            let value = call.argument(0);
            let is_missing = value.is_null();
            let empty = || Value::Array(PhpArray::new());
            write(this, property, if is_missing { empty() } else { value })
        });
        register_method(EXPORT_TEMPLATE, name, body);
    }
}

/// Declares the methods of the entity.
pub fn register() {
    register_columns();
    for (get, set, name) in TEXTS {
        let getter = method(move |this, _| text_option(this, name));
        register_method(EXPORT_TEMPLATE, get, getter);
        let setter = void_method(move |this, call| set_option(this, name, call.argument(0)));
        register_method(EXPORT_TEMPLATE, set, setter);
    }
    let separator = method(|this, _| {
        let separator = text(&option(this, "separator")?);
        Ok(separator.unwrap_or_else(|| ",".to_owned()).into())
    });
    register_method(EXPORT_TEMPLATE, "getSeparator", separator);
    let set = void_method(|this, call| set_separator(this, &call.argument(0)));
    register_method(EXPORT_TEMPLATE, "setSeparator", set);
    let orientation = method(|this, _| text_option(this, "orientation"));
    register_method(EXPORT_TEMPLATE, "getOrientation", orientation);
    let set = void_method(|this, call| set_orientation(this, &call.argument(0)));
    register_method(EXPORT_TEMPLATE, "setOrientation", set);
    let columns = method(|this, _| summary_columns(this));
    register_method(EXPORT_TEMPLATE, "getSummaryColumns", columns);
    let set = void_method(|this, call| set_summary_columns(this, &call.argument(0)));
    register_method(EXPORT_TEMPLATE, "setSummaryColumns", set);
    let is_available = method(|this, _| {
        let access = option(this, USER_ACCESS)?;
        Ok(Value::Bool(matches!(access, Value::Bool(true))))
    });
    register_method(EXPORT_TEMPLATE, "isAvailableForAll", is_available);
    let set = void_method(|this, call| {
        set_option(this, USER_ACCESS, Value::Bool(call.argument(0).is_truthy()))
    });
    register_method(EXPORT_TEMPLATE, "setAvailableForAll", set);
}
