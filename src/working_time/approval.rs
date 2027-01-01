//! `approveMonth()` and `unlockMonth()` of
//! `src/WorkingTime/WorkingTimeService.php`: the working times of an approved
//! month do not change with the records or with the contract.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use super::year::Month;
use super::{LATEST_APPROVAL, latest_for_preference};
use crate::date_time_factory::in_utc;
use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::USER;
use crate::user::entity::set_preference;

const DATE: &str = "Y-m-d";

/// Runs the changes of the days, all or none, and stores the last approved day
/// of the user.
fn change_days(
    database: &RequestDatabase,
    user: i64,
    change: impl FnOnce() -> Result<(), Thrown>,
) -> Result<(), Thrown> {
    let manager = database.manager()?;
    run_now(manager.begin_transaction())?;
    if let Err(error) = change() {
        run_now(manager.rollback())?;
        return Err(error);
    }
    run_now(manager.commit())?;
    if let Some(entity) = run_now(manager.find(USER, user.into()))? {
        let day = latest_for_preference(database, user)?;
        set_preference(&entity, LATEST_APPROVAL, day.as_deref())?;
        database.store(&entity)?;
    }
    Ok(())
}

/// `approveMonth($user, $month, $approvalDate, $approvedBy)`: stores the times
/// of the days that are not approved yet.
///
/// # Errors
///
/// What the database reports.
pub fn approve_month(
    database: &RequestDatabase,
    user: i64,
    month: &Month,
    at: &DateTimeImmutable,
    by: i64,
) -> Result<(), Thrown> {
    let at = in_utc(at)?;
    change_days(database, user, || {
        for day in month.days.iter().filter(|day| !day.is_locked()) {
            let (date, time) = (day.date.format(DATE), &day.time);
            database.execute(
                "INSERT INTO kimai2_working_times (user_id, approved_by, date, expected, actual, approved_at) \
                 VALUES (?, ?, ?, ?, ?, ?) ON DUPLICATE KEY UPDATE approved_by = VALUES(approved_by), \
                 expected = VALUES(expected), actual = VALUES(actual), approved_at = VALUES(approved_at)",
                &php_array![user, by, date, time.expected, time.actual, at.clone()],
            )?;
        }
        Ok(())
    })
}

/// `unlockMonth($month, $unlockedBy)`: deletes the approved times.
///
/// # Errors
///
/// What the database reports.
pub fn unlock_month(database: &RequestDatabase, user: i64, month: &Month) -> Result<(), Thrown> {
    change_days(database, user, || {
        for day in month.days.iter().filter(|day| day.is_locked()) {
            database.execute(
                "DELETE FROM kimai2_working_times \
                 WHERE user_id = ? AND date = ? AND approved_at IS NOT NULL",
                &php_array![user, day.date.format(DATE)],
            )?;
        }
        Ok(())
    })
}
