//! The time records: `src/Repository/TimesheetRepository.php`,
//! `src/Utils/Duration.php` and `src/Timesheet/TrackingMode/*.php`.

pub mod calculators;
pub mod duration;
pub mod money;
pub mod rates;
pub mod record;
pub mod rounding;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, Thrown, Value, php_array};

use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::twig::object::view_object;

/// `App\Entity\Timesheet`.
const TIMESHEET: &str = "App\\Entity\\Timesheet";

/// How a user records the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackingMode {
    Default,
    DurationFixedBegin,
    Punch,
}

impl TrackingMode {
    /// `getActiveMode()`.
    ///
    /// # Errors
    ///
    /// The setting `timesheet.mode` has no known mode.
    pub fn active(configuration: &SystemConfiguration) -> Result<Self, Thrown> {
        let mode = configuration.find("timesheet.mode").to_php_string();
        let mode = mode.unwrap_or_default();
        match mode.as_bytes() {
            b"default" => Ok(Self::Default),
            b"duration_fixed_begin" => Ok(Self::DurationFixedBegin),
            b"punch" => Ok(Self::Punch),
            _ => Err(Thrown::new(
                "Symfony\\Component\\DependencyInjection\\Exception\\ServiceNotFoundException",
                format!(
                    "You have requested a non-existent service \"{}\".",
                    mode.to_string_lossy()
                ),
                0,
            )),
        }
    }

    /// `canEditDuration()`.
    pub const fn can_edit_duration(self) -> bool {
        matches!(self, Self::Default | Self::DurationFixedBegin)
    }

    /// `canSeeBeginAndEndTimes()`.
    pub const fn shows_begin_and_end(self) -> bool {
        !matches!(self, Self::DurationFixedBegin)
    }

    /// `canEditEnd()`.
    pub const fn can_edit_end(self) -> bool {
        matches!(self, Self::Default)
    }
}

/// `Duration::format($seconds)`: hours and minutes.
pub fn format_duration(seconds: i64) -> String {
    let sign = if seconds <= -60 { "-" } else { "" };
    let seconds = seconds.unsigned_abs();
    format!("{sign}{}:{:02}", seconds / 3600, seconds / 60 % 60)
}

/// `getActiveEntries($user, true)`: the newest record of a user that runs.
///
/// # Errors
///
/// What the database reports, or its record has no valid time.
pub fn newest_active(database: &RequestDatabase, user_id: i64) -> Result<Option<Value>, Thrown> {
    let rows = database.rows(
        "SELECT id, start_time, timezone FROM kimai2_timesheet \
         WHERE end_time IS NULL AND user = ? ORDER BY start_time DESC LIMIT 1",
        &php_array![user_id],
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
    let text = |name: &str| {
        let value = field(name).to_php_string().unwrap_or_default();
        value.to_string_lossy().into_owned()
    };
    let invalid = |error: php2rs_compatibility_tools::date::DateError| {
        Thrown::new("Exception", error.to_string(), 0)
    };
    let utc = DateTimeZone::new("UTC").map_err(invalid)?;
    let zone = DateTimeZone::new(&text("timezone")).map_err(invalid)?;
    let begin = DateTimeImmutable::new(&text("start_time"), Some(&utc)).map_err(invalid)?;
    Ok(Some(view_object(
        TIMESHEET,
        [
            ("getId", field("id")),
            ("getBegin", DateTime::object(begin.set_timezone(&zone))),
            ("getEnd", Value::Null),
        ],
    )))
}

/// `getSecondsForDuration($duration)`: a number of seconds, or the seconds
/// since the begin of a record that runs.
///
/// # Errors
///
/// The value is no duration.
pub fn seconds_of(duration: &Value) -> Result<i64, Thrown> {
    match duration {
        Value::Null => Ok(0),
        Value::Int(seconds) => Ok(*seconds),
        Value::String(_) => Ok(php2rs_compatibility_tools::value::ops::to_int(duration)),
        Value::Object(record) => {
            let call = |object: &php2rs_compatibility_tools::value::Object, name| {
                object.call_method(name, &[]).unwrap_or(Ok(Value::Null))
            };
            if !call(record, "getEnd")?.is_null() {
                return match call(record, "getDuration")? {
                    Value::Int(seconds) => Ok(seconds),
                    _ => Ok(0),
                };
            }
            let begin = call(record, "getBegin")?;
            let begin = begin.as_object().map(|begin| call(begin, "getTimestamp"));
            match begin.transpose()? {
                Some(Value::Int(begin)) => Ok(DateTimeImmutable::now().get_timestamp() - begin),
                _ => Err(invalid_duration(duration)),
            }
        }
        _ => Err(invalid_duration(duration)),
    }
}

fn invalid_duration(value: &Value) -> Thrown {
    Thrown::new(
        "TypeError",
        format!(
            "App\\Twig\\LocaleFormatExtensions::duration(): Argument #1 ($duration) must be of \
             type App\\Entity\\Timesheet|string|int|null, {} given",
            value.debug_type()
        ),
        0,
    )
}
