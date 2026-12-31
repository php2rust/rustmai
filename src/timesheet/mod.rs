//! The time records: `src/Repository/TimesheetRepository.php`,
//! `src/Utils/Duration.php` and `src/Timesheet/TrackingMode/*.php`.

pub mod calculators;
pub mod duration;
pub mod favorite;
pub mod money;
pub mod multi_update;
pub mod rates;
pub mod record;
pub mod rounding;
pub mod service;
mod tracking;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use self::record::Timesheet;
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::plugin::plugins;
use crate::twig::object::view_object;
use crate::user::User;

/// `App\Entity\Timesheet`.
const TIMESHEET: &str = "App\\Entity\\Timesheet";

/// `TrackingModeInterface`: how a user records the time, in a plugin.
pub trait PluginMode: Sync {
    /// `getId()`: the value of the setting `timesheet.mode`. The settings show
    /// the text `timesheet.mode_` with the id.
    fn id(&self) -> &'static str;

    /// `create($timesheet, $request)`: gives a new record of the user its
    /// times. The parameters are those of the address.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn create(
        &self,
        configuration: &SystemConfiguration,
        record: &Timesheet,
        user: &User,
        parameters: &PhpArray,
    ) -> Result<(), Thrown>;

    /// `canEditBegin()`.
    fn can_edit_begin(&self) -> bool;

    /// `canEditEnd()`.
    fn can_edit_end(&self) -> bool;

    /// `canEditDuration()`.
    fn can_edit_duration(&self) -> bool;

    /// `canUpdateTimesWithAPI()`. A user who can change the records of others
    /// can always do it.
    fn can_update_times_with_api(&self) -> bool {
        false
    }

    /// `canSeeBeginAndEndTimes()`.
    fn shows_begin_and_end(&self) -> bool;

    /// `getEditTemplate()`.
    fn template(&self) -> &'static str {
        EDIT_TEMPLATE
    }
}

/// The page with the form for a record.
const EDIT_TEMPLATE: &str = "timesheet/edit-default.html.twig";

/// How a user records the time.
#[derive(Clone, Copy)]
pub enum TrackingMode {
    Default,
    DurationFixedBegin,
    Punch,
    Plugin(&'static dyn PluginMode),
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
        let mode = mode.to_string_lossy();
        match &*mode {
            "default" => return Ok(Self::Default),
            "duration_fixed_begin" => return Ok(Self::DurationFixedBegin),
            "punch" => return Ok(Self::Punch),
            _ => {}
        }
        let mut added = plugins().iter().flat_map(|plugin| plugin.tracking_modes());
        let found = added.find(|added| added.id() == mode);
        found.map(|found| Self::Plugin(*found)).ok_or_else(|| {
            Thrown::new(
                "Symfony\\Component\\DependencyInjection\\Exception\\ServiceNotFoundException",
                format!("You have requested a non-existent service \"{mode}\"."),
                0,
            )
        })
    }

    /// `canEditDuration()`.
    pub fn can_edit_duration(self) -> bool {
        match self {
            Self::Plugin(mode) => mode.can_edit_duration(),
            _ => !matches!(self, Self::Punch),
        }
    }

    /// `canSeeBeginAndEndTimes()`.
    pub fn shows_begin_and_end(self) -> bool {
        match self {
            Self::Plugin(mode) => mode.shows_begin_and_end(),
            _ => !matches!(self, Self::DurationFixedBegin),
        }
    }

    /// `canEditEnd()`.
    pub fn can_edit_end(self) -> bool {
        match self {
            Self::Plugin(mode) => mode.can_edit_end(),
            _ => matches!(self, Self::Default),
        }
    }

    /// `canEditBegin()`.
    pub fn can_edit_begin(self) -> bool {
        match self {
            Self::Plugin(mode) => mode.can_edit_begin(),
            _ => matches!(self, Self::Default),
        }
    }

    /// `canUpdateTimesWithAPI()`, for a user without the permission
    /// `edit_other_timesheet`.
    pub fn can_update_times_with_api(self) -> bool {
        match self {
            Self::Plugin(mode) => mode.can_update_times_with_api(),
            _ => matches!(self, Self::Default),
        }
    }

    /// `getEditTemplate()`.
    pub fn template(self) -> &'static str {
        match self {
            Self::Plugin(mode) => mode.template(),
            _ => EDIT_TEMPLATE,
        }
    }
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
        // PHP makes a text or a whole number of a value with another type.
        Value::String(_) | Value::Float(_) | Value::Bool(_) => {
            Ok(php2rs_compatibility_tools::value::ops::to_int(duration))
        }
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
