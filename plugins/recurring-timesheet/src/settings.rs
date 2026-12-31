//! `Recurrence/RecurrenceSettings.php` and `Recurrence/RecurrenceUnit.php`:
//! what the own fields of a record say.

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::own_field::{self, OwnField};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_form::extension::core::types::hidden_type;

pub(crate) const RECURRING: &str = "recurring";
/// The number and the unit, as in `2 week`.
pub(crate) const INTERVAL: &str = "recurring_interval";
pub(crate) const SERIES: &str = "recurring_series";
/// The text for the new records, with placeholders.
pub(crate) const DESCRIPTION: &str = "recurring_description";

pub(crate) const MIN_INTERVAL: i64 = 1;
pub(crate) const MAX_INTERVAL: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub(crate) const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Year];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.name() == name)
    }
}

/// The time between two records of a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Interval {
    pub(crate) amount: i64,
    pub(crate) unit: Unit,
}

impl Interval {
    pub(crate) const WEEK: Self = Self {
        amount: 1,
        unit: Unit::Week,
    };

    /// `parseInterval($value)`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_ascii_whitespace();
        let (amount, unit) = (words.next()?, words.next()?);
        let is_number = amount.len() <= 3 && amount.bytes().all(|byte| byte.is_ascii_digit());
        if !is_number || words.next().is_some() {
            return None;
        }
        Some(Self {
            amount: amount.parse().ok()?,
            unit: Unit::named(&unit.to_ascii_lowercase())?,
        })
    }

    /// `formatInterval($interval, $unit)`.
    pub(crate) fn text(self) -> String {
        format!("{} {}", self.amount, self.unit.name())
    }

    fn is_valid(self) -> bool {
        (MIN_INTERVAL..=MAX_INTERVAL).contains(&self.amount)
    }
}

/// What a record says about its series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) is_recurring: bool,
    /// The interval, which can have a number that is too large.
    pub(crate) interval: Option<Interval>,
    pub(crate) series: Option<String>,
    /// Without it, the new records get the description of the last one.
    pub(crate) description: Option<String>,
}

/// `rawValue($timesheet, $name)`.
fn raw(record: &Timesheet, name: &str) -> Result<Option<String>, Thrown> {
    let Some(field) = own_field::field(record.object(), name)? else {
        return Ok(None);
    };
    let value = own_field::value(&field)?;
    if matches!(value, Value::Array(_) | Value::Object(_)) {
        return Ok(None);
    }
    let blanks = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
    let text = text(&value).map(|text| text.trim_matches(blanks).to_owned());
    Ok(text.filter(|text| !text.is_empty()))
}

/// `writeValue($timesheet, $name, $value)`.
fn write(record: &Timesheet, name: &'static str, value: Value) -> Result<(), Thrown> {
    if let Some(field) = own_field::field(record.object(), name)? {
        return own_field::set_value(&field, value);
    }
    let class = if name == RECURRING {
        YES_NO_TYPE
    } else {
        hidden_type::CLASS
    };
    let field = OwnField {
        is_visible: false,
        value,
        ..OwnField::new(name, class)
    };
    own_field::add(record.object(), &field)
}

/// `generateSeriesId()`: a random UUID.
fn new_series() -> Result<String, Thrown> {
    let mut bytes = random_bytes(16)?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let mut id = String::new();
    for (position, byte) in bytes.iter().enumerate() {
        if matches!(position, 4 | 6 | 8 | 10) {
            id.push('-');
        }
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

impl Settings {
    /// `fromTimesheet($timesheet)`.
    pub(crate) fn of(record: &Timesheet) -> Result<Self, Thrown> {
        let is_recurring = raw(record, RECURRING)?
            .is_some_and(|text| ["1", "true", "yes", "on"].contains(&text.as_str()));
        Ok(Self {
            is_recurring,
            interval: raw(record, INTERVAL)?.and_then(|text| Interval::parse(&text)),
            series: raw(record, SERIES)?,
            description: raw(record, DESCRIPTION)?,
        })
    }

    /// The interval, if its number is permitted.
    pub(crate) fn valid_interval(&self) -> Option<Interval> {
        self.interval.filter(|interval| interval.is_valid())
    }

    /// `clearSeries($timesheet)`.
    pub(crate) fn clear_series(record: &Timesheet) -> Result<(), Thrown> {
        write(record, SERIES, Value::Null)
    }

    /// `disable($timesheet)`: a copy is a record without a series.
    pub(crate) fn disable(record: &Timesheet) -> Result<(), Thrown> {
        write(record, RECURRING, false.into())?;
        Self::clear_series(record)
    }

    /// `synchronize($timesheet)`: a record that starts a series gets a name for
    /// it, and one that is not recurring any more loses it.
    pub(crate) fn synchronize(record: &Timesheet) -> Result<(), Thrown> {
        let settings = Self::of(record)?;
        match (settings.is_recurring, settings.series) {
            (false, Some(_)) => Self::clear_series(record),
            (true, None) => write(record, SERIES, new_series()?.into()),
            _ => Ok(()),
        }
    }
}
