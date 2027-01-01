//! `Controller/McpController.php`: the arguments of a tool. An argument with
//! another type than the expected one does not count.

use kimai_rs::date_time_factory::DateTimeFactory;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use super::Stop;
use crate::oauth::trim;

/// The names of an argument, the first one for the messages.
pub(super) type Names = &'static [&'static str];

pub(super) const ID: Names = &["id"];
pub(super) const CUSTOMER_ID: Names = &["customer_id", "customerId"];
pub(super) const PROJECT_ID: Names = &["project_id", "projectId"];
pub(super) const ACTIVITY_ID: Names = &["activity_id", "activityId"];
pub(super) const USER_ID: Names = &["user_id", "userId"];

/// `parseIntegerValue($value)`.
pub(super) fn integer(value: &Value) -> Option<i64> {
    match value {
        Value::Int(number) => Some(*number),
        Value::String(text) => {
            let text = text.to_string_lossy();
            let text = trim(&text);
            let digits = text.strip_prefix('-').unwrap_or(text);
            let is_number =
                !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
            is_number.then(|| to_int(&text.into()))
        }
        _ => None,
    }
}

/// A text without the spaces around it, in lower case.
pub(super) fn word(value: &Value) -> Option<String> {
    let Value::String(text) = value else {
        return None;
    };
    Some(trim(&text.to_string_lossy()).to_ascii_lowercase())
}

/// Each value only once, at its first place.
fn unique<T: PartialEq>(values: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut found = Vec::new();
    for value in values {
        if !found.contains(&value) {
            found.push(value);
        }
    }
    found
}

/// The ids and the names of tags that the arguments have.
pub(super) struct Tags {
    pub ids: Vec<i64>,
    pub names: Vec<String>,
}

/// The arguments of a call.
#[derive(Clone, Copy)]
pub(super) struct Arguments<'a>(pub &'a PhpArray);

impl<'a> Arguments<'a> {
    /// `getArgument($arguments, $keys)`.
    pub(super) fn get(self, names: Names) -> &'a Value {
        let mut names = names.iter();
        let value = names.find_map(|name| self.0.get(&Key::from(*name)));
        value.unwrap_or(&Value::Null)
    }

    /// `hasAnyArgument($arguments, $keys)`.
    pub(super) fn has(self, names: Names) -> bool {
        let mut names = names.iter();
        names.any(|name| self.0.contains_key(&Key::from(*name)))
    }

    /// `getIntArgument($arguments, $keys)`.
    pub(super) fn integer(self, names: Names) -> Option<i64> {
        integer(self.get(names))
    }

    /// An id that must be there.
    pub(super) fn id(self, names: Names) -> Result<i64, Stop> {
        let id = self.integer(names).filter(|id| *id > 0);
        id.ok_or_else(|| {
            let name = names.first().unwrap_or(&"id");
            Stop::Argument(format!("Argument \"{name}\" must be a positive integer."))
        })
    }

    /// `getFloatArgument($arguments, $keys)`.
    pub(super) fn float(self, names: Names) -> Option<f64> {
        let value = self.get(names);
        let is_number = match value {
            Value::Int(_) | Value::Float(_) => true,
            Value::String(text) => is_numeric(text.as_bytes()),
            _ => false,
        };
        is_number.then(|| to_float(value))
    }

    /// `getBoolArgument($arguments, $keys)`.
    pub(super) fn flag(self, names: Names) -> Option<bool> {
        flag(self.get(names))
    }

    /// `getStringArgument($arguments, $keys)`.
    pub(super) fn text(self, names: Names) -> Option<String> {
        let Value::String(text) = self.get(names) else {
            return None;
        };
        Some(trim(&text.to_string_lossy()).to_owned())
    }

    /// A text that must be there.
    pub(super) fn required(self, name: Names) -> Result<String, Stop> {
        let text = self.text(name).filter(|text| !text.is_empty());
        text.ok_or_else(|| {
            let name = name.first().unwrap_or(&"name");
            Stop::Argument(format!("Argument \"{name}\" is required."))
        })
    }

    /// `getIntListArgument($arguments, $keys)`.
    pub(super) fn ids(self, names: Names) -> Vec<i64> {
        let Value::Array(values) = self.get(names) else {
            return Vec::new();
        };
        unique(values.values().filter_map(integer).filter(|id| *id > 0))
    }

    /// `getStringListArgument($arguments, $keys)`.
    fn texts(self, names: Names) -> Vec<String> {
        let Value::Array(values) = self.get(names) else {
            return Vec::new();
        };
        let texts = values.values().filter_map(|value| match value {
            Value::String(text) => Some(trim(&text.to_string_lossy()).to_owned()),
            _ => None,
        });
        unique(texts.filter(|text| !text.is_empty()))
    }

    /// The tags of the arguments `tag_ids`, `tag_names` and `tags`. The last
    /// one has ids and names.
    pub(super) fn tags(self) -> Tags {
        let mut ids = self.ids(&["tag_ids"]);
        let mut names = self.texts(&["tag_names"]);
        let mixed: Vec<Value> = match self.get(&["tags"]) {
            Value::Array(values) => values.values().cloned().collect(),
            Value::String(text) => {
                let text = text.to_string_lossy();
                text.split(',').map(Value::from).collect()
            }
            _ => Vec::new(),
        };
        for value in &mixed {
            if let Some(id) = integer(value).filter(|id| *id > 0) {
                ids.push(id);
            } else if let Value::String(text) = value {
                let text = text.to_string_lossy();
                let text = trim(&text);
                if !text.is_empty() {
                    names.push(text.to_owned());
                }
            }
        }
        Tags {
            ids: unique(ids),
            names: unique(names),
        }
    }

    /// `getDateTimeArgument($arguments, $keys, $user)`: a date that is not
    /// valid does not count.
    pub(super) fn date(self, names: Names, dates: &DateTimeFactory) -> Option<DateTimeImmutable> {
        date(&self.text(names)?, dates)
    }

    /// `getStrictMutableDateTimeArgument($arguments, $keys, $user)`.
    pub(super) fn strict_date(
        self,
        names: Names,
        dates: &DateTimeFactory,
    ) -> Result<Option<DateTimeImmutable>, Stop> {
        let error = |kind| {
            let name = names.first().unwrap_or(&"begin");
            Stop::Argument(format!("Argument \"{name}\" must be a {kind}."))
        };
        if self.get(names).is_null() {
            return Ok(None);
        }
        let text = self.text(names).ok_or_else(|| error("datetime string"))?;
        if text.is_empty() {
            return Ok(None);
        }
        let date = date(&text, dates).ok_or_else(|| error("valid datetime"))?;
        Ok(Some(date))
    }
}

/// `parseDateTime($value, $user)`.
pub(super) fn date(text: &str, dates: &DateTimeFactory) -> Option<DateTimeImmutable> {
    let text = trim(text);
    if text.is_empty() {
        return None;
    }
    dates.date(text).ok()
}

/// A value that means yes or no.
pub(super) fn flag(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(flag) => Some(*flag),
        Value::Int(1) => Some(true),
        Value::Int(0) => Some(false),
        value => match word(value)?.as_str() {
            "1" | "true" | "yes" => Some(true),
            "0" | "false" | "no" => Some(false),
            _ => None,
        },
    }
}
