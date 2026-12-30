//! `src/WorkingTime/WorkingTimeService.php`: until which day the working
//! times of a user are approved.

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::date_time_factory::start_of_day;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::user::User;

/// `WorkingTimeService::LATEST_APPROVAL_PREF`: the setting of a user that
/// keeps the day, so that a page does not need to calculate it.
const LATEST_APPROVAL: &str = "_latest_approval";

/// The first value of the first row, if there is a row.
fn first(rows: &[PhpArray], name: &str) -> Option<Value> {
    let row = rows.first()?;
    Some(row.get(&Key::from(name)).cloned().unwrap_or_default())
}

/// `getLatestApprovalDate($user)`. The first call for a user stores the
/// result, also when no day is approved.
fn latest_approval(
    database: &RequestDatabase,
    user: &User,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let stored = database.rows(
        "SELECT value FROM kimai2_user_preferences WHERE user_id = ? AND name = ? LIMIT 1",
        &php_array![user.id(), LATEST_APPROVAL],
    )?;
    let date = if let Some(value) = first(&stored, "value") {
        text(&value)
    } else {
        let days = database.rows(
            "SELECT MAX(DATE(date)) AS day FROM kimai2_working_times \
             WHERE user_id = ? AND approved_at IS NOT NULL",
            &php_array![user.id()],
        )?;
        let day = first(&days, "day").as_ref().and_then(text);
        let date = day.map(|day| format!("{day} 00:00:00"));
        let value = date.as_deref().map_or(Value::Null, Value::from);
        database.execute(
            "INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (?, ?, ?)",
            &php_array![user.id(), LATEST_APPROVAL, value],
        )?;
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
/// # Errors
///
/// What the database reports.
pub fn is_approved(
    database: &RequestDatabase,
    user: &User,
    date: &DateTimeImmutable,
) -> Result<bool, Thrown> {
    let Some(latest) = latest_approval(database, user)? else {
        return Ok(false);
    };
    Ok(start_of_day(date)? <= latest)
}
