//! `Service/GuidelinesSettings.php`.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Thrown, Value};

pub(crate) const CONTENT: &str = "guidelines.content";
pub(crate) const UPDATED_AT: &str = "guidelines.updated_at";
pub(crate) const UPDATED_BY: &str = "guidelines.updated_by";
pub(crate) const DESCRIPTION_REQUIRED: &str = "guidelines.description_required";
pub(crate) const DESCRIPTION_MIN_LENGTH: &str = "guidelines.description_min_length";
pub(crate) const DESCRIPTION_REQUIRED_SINCE: &str = "guidelines.description_required_since";
pub(crate) const FUTURE_MODE: &str = "guidelines.future_mode";
pub(crate) const FUTURE_MINUTES: &str = "guidelines.future_minutes";

/// Only the setting of the program counts.
pub(crate) const MODE_KIMAI: &str = "kimai";
/// Until the end of today.
const MODE_SAME_DAY: &str = "same_day";
/// Until some minutes from now.
const MODE_MINUTES: &str = "minutes";
pub(crate) const MODES: [&str; 3] = [MODE_KIMAI, MODE_SAME_DAY, MODE_MINUTES];
/// The column in the database has 64 kB; a letter can have 4 bytes.
pub(crate) const MAX_CONTENT_LENGTH: usize = 20_000;
pub(crate) const MAX_MIN_LENGTH: i64 = 200;
pub(crate) const MAX_FUTURE_MINUTES: i64 = 1_440;

/// The first values. The rules are off, so that the plugin alone stops
/// nobody.
pub(crate) fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        (CONTENT, include_str!("guidelines.md").trim().into()),
        (UPDATED_AT, "".into()),
        (UPDATED_BY, "".into()),
        (DESCRIPTION_REQUIRED, false.into()),
        (DESCRIPTION_MIN_LENGTH, 5.into()),
        (DESCRIPTION_REQUIRED_SINCE, "".into()),
        (FUTURE_MODE, MODE_KIMAI.into()),
        (FUTURE_MINUTES, 120.into()),
    ]
}

/// How far in the future a record can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Future {
    Kimai,
    SameDay,
    Minutes(i64),
}

/// `isDate($value)`.
pub(crate) fn is_date(value: &str) -> bool {
    let date = DateTimeImmutable::create_from_format("!Y-m-d", value, None);
    date.is_ok_and(|date| date.format("Y-m-d") == value)
}

/// The settings of the plugin.
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    fn text(&self, name: &str) -> String {
        text(&self.0.find(name)).unwrap_or_default()
    }

    pub(crate) fn content(&self) -> String {
        self.text(CONTENT)
    }

    /// When the text changed, in this time zone.
    pub(crate) fn updated_at(&self, timezone: &str) -> Result<Value, Thrown> {
        let value = self.text(UPDATED_AT);
        let date = DateTimeImmutable::new(&value, None).ok();
        let Some(date) = date.filter(|_| !value.is_empty()) else {
            return Ok(Value::Null);
        };
        let zone = DateTimeZone::new(timezone).map_err(|error| thrown(&error))?;
        Ok(DateTime::object(date.set_timezone(&zone)))
    }

    /// The name of the user who changed the text.
    pub(crate) fn updated_by(&self) -> String {
        self.text(UPDATED_BY)
    }

    pub(crate) fn is_description_required(&self) -> bool {
        self.0.find(DESCRIPTION_REQUIRED).is_truthy()
    }

    pub(crate) fn min_length(&self) -> i64 {
        to_int(&self.0.find(DESCRIPTION_MIN_LENGTH)).clamp(1, MAX_MIN_LENGTH)
    }

    /// The first day that needs a description. Older records can stay as they
    /// are.
    pub(crate) fn required_since(&self) -> Option<String> {
        Some(self.text(DESCRIPTION_REQUIRED_SINCE)).filter(|day| is_date(day))
    }

    pub(crate) fn future_minutes(&self) -> i64 {
        to_int(&self.0.find(FUTURE_MINUTES)).clamp(1, MAX_FUTURE_MINUTES)
    }

    pub(crate) fn future(&self) -> Future {
        match self.text(FUTURE_MODE).as_str() {
            MODE_SAME_DAY => Future::SameDay,
            MODE_MINUTES => Future::Minutes(self.future_minutes()),
            _ => Future::Kimai,
        }
    }

    pub(crate) fn future_mode(&self) -> &'static str {
        match self.future() {
            Future::Kimai => MODE_KIMAI,
            Future::SameDay => MODE_SAME_DAY,
            Future::Minutes(_) => MODE_MINUTES,
        }
    }
}
