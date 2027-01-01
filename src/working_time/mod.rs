//! `src/WorkingTime/WorkingTimeService.php`: until which day the working
//! times of a user are approved.

pub mod approval;
pub mod mode;
pub mod summary;
pub mod year;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::configuration::SystemConfiguration;
use crate::date_time_factory::start_of_day;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::USER;
use crate::user::User;
use crate::user::entity::set_preference;
use crate::user::service::add_default_preferences;

/// `WorkingTimeService::LATEST_APPROVAL_PREF`: the setting of a user that
/// keeps the day, so that a page does not need to calculate it.
const LATEST_APPROVAL: &str = "_latest_approval";

/// The first value of the first row, if there is a row.
fn first(rows: &[PhpArray], name: &str) -> Option<Value> {
    let row = rows.first()?;
    Some(row.get(&Key::from(name)).cloned().unwrap_or_default())
}

/// `getLatestApprovalDate($user)` of the repository: the last approved day as
/// `Y-m-d`.
///
/// # Errors
///
/// What the database reports.
pub fn last_approved_day(database: &RequestDatabase, user: i64) -> Result<Option<String>, Thrown> {
    let days = database.rows(
        "SELECT MAX(DATE(date)) AS day FROM kimai2_working_times \
         WHERE user_id = ? AND approved_at IS NOT NULL",
        &php_array![user],
    )?;
    Ok(first(&days, "day").as_ref().and_then(text))
}

/// The last approved day in the format of the preference.
fn latest_for_preference(database: &RequestDatabase, user: i64) -> Result<Option<String>, Thrown> {
    let day = last_approved_day(database, user)?;
    Ok(day.map(|day| format!("{day} 00:00:00")))
}

/// `getLatestApprovalDate($user)`. The first call for a user stores the
/// result, also when no day is approved.
///
/// # Errors
///
/// What the database reports.
pub fn latest_approval(
    database: &RequestDatabase,
    user: &User,
    configuration: Option<&SystemConfiguration>,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let stored = database.rows(
        "SELECT value FROM kimai2_user_preferences WHERE user_id = ? AND name = ? LIMIT 1",
        &php_array![user.id(), LATEST_APPROVAL],
    )?;
    let date = if let Some(value) = first(&stored, "value") {
        text(&value)
    } else {
        let date = latest_for_preference(database, user.id())?;
        if let Some(entity) = run_now(database.manager()?.find(USER, user.id().into()))? {
            if let Some(configuration) = configuration {
                add_default_preferences(configuration, &entity)?;
            }
            set_preference(&entity, LATEST_APPROVAL, date.as_deref())?;
            database.store(&entity)?;
        }
        date
    };
    let Some(date) = date else {
        return Ok(None);
    };
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let date = DateTimeImmutable::new(&date, Some(&zone));
    date.map(Some).map_err(|error| thrown(&error))
}

/// `isApproved($user, $date)`: nobody can change the records of this day.
///
/// The signed-in user has the default preferences of the `configuration`,
/// which the database gets with the day.
///
/// # Errors
///
/// What the database reports.
pub fn is_approved(
    database: &RequestDatabase,
    user: &User,
    configuration: Option<&SystemConfiguration>,
    date: &DateTimeImmutable,
) -> Result<bool, Thrown> {
    let Some(latest) = latest_approval(database, user, configuration)? else {
        return Ok(false);
    };
    Ok(start_of_day(date)? <= latest)
}
