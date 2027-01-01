//! `Domain/FilmDayPatch.php`: some values of a day, from the API and from the
//! form of a record.

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_INT, filter_var};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use super::fields::{
    DayFields, MAX_BREAK, MAX_EXTRA_PAY_CENTS, MAX_PRODUCTION_DAY, MAX_SHOOTING_DAY,
};
use super::names::{DayCategory, DayType};
use super::note::{MAX_LENGTH, clean, length};
use super::units::invalid_argument;

/// One value that changes.
#[derive(Debug, Clone)]
enum Change {
    Break(Option<i64>),
    Catering(bool),
    Category(Option<DayCategory>),
    Kind(DayType),
    ProductionDay(Option<i64>),
    Note(Option<String>),
    ExtraPay(i64),
    ShootingDay(Option<i64>),
}

/// `FilmDayPatch`.
#[derive(Debug, Clone)]
pub(crate) struct Patch(Vec<Change>);

fn number(value: &Value, min: i64, max: i64, name: &str) -> Result<Option<i64>, Thrown> {
    if value.is_null() {
        return Ok(None);
    }
    let parsed = match value {
        Value::Bool(_) => None,
        value => match filter_var(value, FILTER_VALIDATE_INT, &Value::Null) {
            Ok(Value::Int(number)) => Some(number),
            _ => None,
        },
    };
    let parsed = parsed.filter(|number| (min..=max).contains(number));
    parsed.map(Some).ok_or_else(|| {
        let message = format!("{name} must be an integer from {min} to {max}.");
        invalid_argument(message)
    })
}

fn catering(value: &Value) -> Result<bool, Thrown> {
    match value {
        Value::Bool(has_catering) => Ok(*has_catering),
        Value::Int(0) => Ok(false),
        Value::Int(1) => Ok(true),
        _ => Err(invalid_argument("catering must be a boolean.")),
    }
}

/// A value for a message. `other` stands for a list and for no value.
fn shown(value: &Value, other: &str) -> String {
    match value {
        Value::Null | Value::Array(_) | Value::Object(_) => other.to_owned(),
        value => value
            .to_php_string()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

fn name_of(value: &Value) -> Option<String> {
    match value {
        Value::String(name) => Some(name.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn category(value: &Value) -> Result<Option<DayCategory>, Thrown> {
    let name = name_of(value);
    if value.is_null() || name.as_deref() == Some("") {
        return Ok(None);
    }
    let category = name.and_then(|name| DayCategory::of(&name));
    category.map(Some).ok_or_else(|| {
        let message = format!("Unknown category \"{}\".", shown(value, value.gettype()));
        invalid_argument(message)
    })
}

fn kind(value: &Value) -> Result<DayType, Thrown> {
    let kind = name_of(value).and_then(|name| DayType::of(&name));
    kind.ok_or_else(|| invalid_argument(format!("Unknown dayType \"{}\".", shown(value, ""))))
}

fn note(value: &Value) -> Result<Option<String>, Thrown> {
    if value.is_null() {
        return Ok(None);
    }
    let note = name_of(value).filter(|note| length(note) <= MAX_LENGTH);
    let note = note.ok_or_else(|| {
        let message = format!("note must be a string of at most {MAX_LENGTH} characters.");
        invalid_argument(message)
    })?;
    Ok(clean(Some(&note)))
}

impl Patch {
    /// `fromArray($body)`.
    pub(crate) fn from_array(body: &PhpArray) -> Result<Self, Thrown> {
        let mut changes = Vec::new();
        let sent = |name: &'static str| body.get(&Key::from(name)).map(|value| (value, name));
        if let Some((value, name)) = sent("breakMinutes") {
            changes.push(Change::Break(number(value, 0, MAX_BREAK, name)?));
        }
        if let Some((value, _)) = sent("catering") {
            changes.push(Change::Catering(catering(value)?));
        }
        if let Some((value, _)) = sent("category") {
            changes.push(Change::Category(category(value)?));
        }
        if let Some((value, _)) = sent("dayType") {
            changes.push(Change::Kind(kind(value)?));
        }
        if let Some((value, name)) = sent("productionDay") {
            let day = number(value, 1, MAX_PRODUCTION_DAY, name)?;
            changes.push(Change::ProductionDay(day));
        }
        if let Some((value, _)) = sent("note") {
            changes.push(Change::Note(note(value)?));
        }
        if let Some((value, name)) = sent("extraPayCents") {
            let cents = number(value, 0, MAX_EXTRA_PAY_CENTS, name)?;
            changes.push(Change::ExtraPay(cents.unwrap_or_default()));
        }
        if let Some((value, name)) = sent("shootingDayNumber") {
            let day = number(value, 1, MAX_SHOOTING_DAY, name)?;
            changes.push(Change::ShootingDay(day));
        }
        Ok(Self(changes))
    }

    /// `applyTo($day)`.
    pub(crate) fn apply(&self, fields: &mut DayFields) {
        for change in &self.0 {
            match change {
                Change::Break(minutes) => fields.break_minutes = *minutes,
                Change::Catering(has_catering) => fields.has_catering = *has_catering,
                Change::Category(category) => fields.category = *category,
                Change::Kind(kind) => fields.kind = *kind,
                Change::ProductionDay(day) => fields.production_day = *day,
                Change::ExtraPay(cents) => fields.extra_pay_cents = *cents,
                Change::ShootingDay(day) => fields.shooting_day = *day,
                Change::Note(_) => {}
            }
        }
    }

    /// `hasNote()`.
    pub(crate) fn has_note(&self) -> bool {
        let mut changes = self.0.iter();
        changes.any(|change| matches!(change, Change::Note(_)))
    }

    /// `noteText()`.
    pub(crate) fn note(&self) -> Option<&str> {
        self.0.iter().find_map(|change| match change {
            Change::Note(note) => note.as_deref(),
            _ => None,
        })
    }
}
