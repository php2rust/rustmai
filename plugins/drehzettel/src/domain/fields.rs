//! `Domain/FilmDayDraft.php` and `Domain/FilmDayDraftReader.php`: what a user
//! tells about a day, from the form of the week.

use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::{to_float, to_int, to_string};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use super::names::{DayCategory, DayType};
use super::note::join;
use super::units::cents;

pub(crate) const MAX_BREAK: i64 = 720;
pub(crate) const MAX_PRODUCTION_DAY: i64 = 7;
pub(crate) const MAX_EXTRA_PAY_CENTS: i64 = 10_000_000;
pub(crate) const MAX_SHOOTING_DAY: i64 = 999;

/// The values of a film day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DayFields {
    /// Without a value, the rules have a default one.
    pub(crate) break_minutes: Option<i64>,
    pub(crate) has_catering: bool,
    /// Without a value, the calendar tells it.
    pub(crate) category: Option<DayCategory>,
    pub(crate) kind: DayType,
    pub(crate) production_day: Option<i64>,
    pub(crate) extra_pay_cents: i64,
    pub(crate) shooting_day: Option<i64>,
}

impl DayFields {
    /// A day that nobody told anything about.
    pub(crate) const fn new(has_catering: bool) -> Self {
        Self {
            break_minutes: None,
            has_catering,
            category: None,
            kind: DayType::Workday,
            production_day: None,
            extra_pay_cents: 0,
            shooting_day: None,
        }
    }
}

/// `FilmDayDraft`: a day that is not stored yet.
#[derive(Debug, Clone)]
pub(crate) struct Draft {
    pub(crate) fields: DayFields,
    pub(crate) note: Option<String>,
}

/// `(string) $value`.
fn text(value: &Value) -> String {
    let text = to_string(value).unwrap_or_default();
    text.to_string_lossy().into_owned()
}

fn is_checked(value: &Value) -> bool {
    match value {
        Value::Bool(is_on) => *is_on,
        Value::Int(number) => *number == 1,
        Value::String(text) => {
            matches!(&*text.to_string_lossy(), "1" | "on" | "yes" | "true")
        }
        _ => false,
    }
}

/// A number, moved into the limits. Other texts are no number.
fn number(value: &Value, min: i64, max: i64) -> Option<i64> {
    let is_number = match value {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(text) => is_numeric(text.as_bytes()),
        _ => false,
    };
    is_number.then(|| to_int(value).clamp(min, max))
}

fn amount(value: &Value) -> i64 {
    let text = text(value).trim().replace(',', ".");
    if is_numeric(text.as_bytes()) {
        cents(to_float(&Value::from(text))).clamp(0, MAX_EXTRA_PAY_CENTS)
    } else {
        0
    }
}

/// `read($data, $stored, $storedNote, $defaultCatering)`: a value that the
/// form does not have stays.
pub(crate) fn read(data: &PhpArray, stored: DayFields, stored_note: Option<String>) -> Draft {
    let mut draft = Draft {
        fields: stored,
        note: stored_note,
    };
    let sent = |name: &str| data.get(&Key::from(name));
    let fields = &mut draft.fields;
    if let Some(value) = sent("break") {
        fields.break_minutes = number(value, 0, MAX_BREAK);
    }
    if let Some(value) = sent("catering") {
        fields.has_catering = is_checked(value);
    }
    if let Some(value) = sent("category") {
        fields.category = DayCategory::of(&text(value));
    }
    if let Some(value) = sent("type") {
        fields.kind = DayType::of(&text(value)).unwrap_or(DayType::Workday);
    }
    if let Some(value) = sent("production_day") {
        fields.production_day = number(value, 1, MAX_PRODUCTION_DAY);
    }
    if let Some(value) = sent("extra_pay") {
        fields.extra_pay_cents = amount(value);
    }
    if let Some(value) = sent("shooting_day") {
        fields.shooting_day = number(value, 1, MAX_SHOOTING_DAY);
    }
    if let Some(value) = sent("note") {
        draft.note = join([text(value).as_str()]);
    }
    draft
}
