//! Stores the approvals: the other part of
//! `Repository/ApprovalRepository.php`, with
//! `Repository/ApprovalHistoryRepository.php` and
//! `Repository/ApprovalTimesheetRepository.php`.

use kimai_rs::controller::signed_in;
use kimai_rs::date_time_factory::{end_of_day, in_utc, modify};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, text};
use kimai_rs::doctrine::mapping::{CUSTOMER, TIMESHEET};
use kimai_rs::error::exception;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::settings::{FREE_DAYS_CUSTOMER, Settings};
use crate::status::{APPROVED, NOT_SUBMITTED, SUBMITTED};
use crate::week::Weeks;
use crate::work::{Contract, DAY, date, durations, field, number, string};

/// `Approval`: a week that a user submitted.
#[derive(Debug, Clone)]
pub(crate) struct Approval {
    pub(crate) id: i64,
    pub(crate) user: i64,
    /// The first and the last day as `Y-m-d`.
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) expected: i64,
}

impl Approval {
    fn of(row: &PhpArray) -> Self {
        Self {
            id: number(row, "id"),
            user: number(row, "user_id"),
            start: string(row, "start_date"),
            end: string(row, "end_date"),
            expected: number(row, "expected_duration"),
        }
    }

    /// The first approval of a query, whose conditions are `filter`.
    fn first(
        database: &RequestDatabase,
        filter: &str,
        values: &PhpArray,
    ) -> Result<Option<Self>, Thrown> {
        let sql = format!("SELECT * FROM kimai2_ext_approval WHERE {filter} LIMIT 1");
        Ok(database.rows(&sql, values)?.first().map(Self::of))
    }

    pub(crate) fn find(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        Self::first(database, "id = ?", &php_array![id])
    }

    /// `findApprovalForUser($user, $begin, $end)`.
    pub(crate) fn of_week(
        database: &RequestDatabase,
        user: i64,
        [start, end]: [&str; 2],
    ) -> Result<Option<Self>, Thrown> {
        let filter = "user_id = ? AND start_date = ? AND end_date = ? ORDER BY id DESC";
        Self::first(database, filter, &php_array![user, start, end])
    }

    /// The approval of a user that was made last for a first day.
    pub(crate) fn newest(
        database: &RequestDatabase,
        user: i64,
        start: &str,
    ) -> Result<Option<Self>, Thrown> {
        let filter = "user_id = ? AND start_date = ? ORDER BY creation_date DESC, id DESC";
        Self::first(database, filter, &php_array![user, start])
    }

    /// The status that was stored last.
    pub(crate) fn status(&self, database: &RequestDatabase) -> Result<Option<String>, Thrown> {
        self.status_by(database, "h.id DESC")
    }

    /// `findLastStatus($id)`: the status with the latest date.
    pub(crate) fn latest_status(
        &self,
        database: &RequestDatabase,
    ) -> Result<Option<String>, Thrown> {
        self.status_by(database, "h.date DESC, h.id DESC")
    }

    fn status_by(&self, database: &RequestDatabase, order: &str) -> Result<Option<String>, Thrown> {
        let sql = format!(
            "SELECT s.name FROM kimai2_ext_approval_history h \
             INNER JOIN kimai2_ext_approval_status s ON s.id = h.status_id \
             WHERE h.approval_id = ? ORDER BY {order} LIMIT 1"
        );
        let rows = database.rows(&sql, &php_array![self.id])?;
        Ok(rows.first().and_then(|row| text(field(row, "name"))))
    }

    /// `checkLastStatus()`: the last approval of the same week has this
    /// status.
    pub(crate) fn has_status(
        &self,
        database: &RequestDatabase,
        status: &str,
    ) -> Result<bool, Thrown> {
        let last = Self::of_week(database, self.user, [&self.start, &self.end])?;
        let last = last.map(|last| last.status(database)).transpose()?;
        Ok(last.flatten().is_none_or(|last| last == status))
    }

    /// `createNewApproveHistory()`: the signed-in user changes the status.
    pub(crate) fn change(
        &self,
        services: &Services,
        status: &str,
        message: Option<&str>,
        time: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        let user = signed_in(services).map_err(|error| exception(&error))?;
        let sql = "INSERT INTO kimai2_ext_approval_history \
                   (approval_id, user_id, status_id, date, message) \
                   SELECT ?, ?, MIN(id), ?, ? FROM kimai2_ext_approval_status WHERE name = ?";
        let message = message.map_or(Value::Null, Value::from);
        let values = php_array![self.id, user.id(), in_utc(time)?, message, status];
        services.database.execute(sql, &values).map(drop)
    }

    /// `findAllLaterApprovals($id)`, which are then open again.
    pub(crate) fn reset_later(
        &self,
        services: &Services,
        weeks: &Weeks<'_>,
        user: &User,
    ) -> Result<(), Thrown> {
        let database = &services.database;
        for week in weeks.all(std::slice::from_ref(user))? {
            let is_closed = [APPROVED, SUBMITTED].contains(&week.status.as_str());
            if !is_closed || week.start <= self.end {
                continue;
            }
            // The approvals of the week in the order of their first change.
            let sql = "SELECT ap.* FROM kimai2_ext_approval ap \
                       INNER JOIN kimai2_ext_approval_history h ON h.approval_id = ap.id \
                       WHERE ap.start_date = ? AND ap.user_id = ? \
                       GROUP BY ap.id ORDER BY MIN(h.date) DESC, ap.id DESC LIMIT 1";
            let rows = database.rows(sql, &php_array![week.start, user.id()])?;
            if let Some(later) = rows.first().map(Self::of) {
                let message = Some("Reset due to earlier approval cancellation");
                later.change(services, NOT_SUBMITTED, message, &date("now")?)?;
            }
        }
        Ok(())
    }
}

/// `getActualWorkingDurationStatistic($user, $begin, $end)`.
fn worked(
    database: &RequestDatabase,
    user: i64,
    [begin, end]: [&DateTimeImmutable; 2],
) -> Result<i64, Thrown> {
    let sql = "SELECT COALESCE(SUM(duration), 0) AS duration FROM kimai2_timesheet \
               WHERE end_time IS NOT NULL AND start_time BETWEEN ? AND ? AND user = ?";
    let rows = database.rows(sql, &php_array![in_utc(begin)?, in_utc(end)?, user])?;
    Ok(rows.first().map_or(0, |row| number(row, "duration")))
}

/// `createApproval($date, $user)` with its status: nothing, if the week is
/// submitted or approved.
pub(crate) fn submit(
    services: &Services,
    day: &str,
    user: &User,
) -> Result<Option<Approval>, Thrown> {
    let database = &services.database;
    let begin = date(day)?;
    let end = end_of_day(&modify(&begin, "next sunday")?)?;
    let mut approval = Approval {
        id: 0,
        user: user.id(),
        start: begin.format(DAY),
        end: end.format(DAY),
        expected: Contract::load(database, user)?.expected(&begin, &end)?,
    };
    if !approval.has_status(database, NOT_SUBMITTED)? {
        return Ok(None);
    }
    let sql = "INSERT INTO kimai2_ext_approval \
               (user_id, start_date, end_date, expected_duration, actual_duration, creation_date) \
               VALUES (?, ?, ?, ?, ?, ?)";
    let now = date("now")?;
    let values = php_array![
        approval.user,
        approval.start.as_str(),
        approval.end.as_str(),
        approval.expected,
        worked(database, approval.user, [&begin, &end])?,
        in_utc(&now)?,
    ];
    database.execute(sql, &values)?;
    let rows = database.rows("SELECT LAST_INSERT_ID() AS id", &PhpArray::new())?;
    approval.id = rows.first().map_or(0, |row| number(row, "id"));
    approval.change(services, SUBMITTED, None, &now)?;
    Ok(Some(approval))
}

/// `updateExpectedActualDurationForUser($user)`.
pub(crate) fn update_durations(database: &RequestDatabase, user: &User) -> Result<(), Thrown> {
    let contract = Contract::load(database, user)?;
    let sql = "SELECT * FROM kimai2_ext_approval WHERE user_id = ?";
    for row in database.rows(sql, &php_array![user.id()])? {
        let approval = Approval::of(&row);
        let [begin, end] = [date(&approval.start)?, end_of_day(&date(&approval.end)?)?];
        let durations = durations(database, &contract, [&begin, &end], 0)?;
        let sql = "UPDATE kimai2_ext_approval SET expected_duration = ?, actual_duration = ? \
                   WHERE id = ?";
        let values = php_array![durations.expected, durations.actual, approval.id];
        database.execute(sql, &values)?;
    }
    Ok(())
}

/// `updateDaysOff($user)`: a day off has the time that the user has to work.
pub(crate) fn update_days_off(
    database: &RequestDatabase,
    settings: &Settings,
    user: &User,
) -> Result<(), Thrown> {
    let manager = database.manager()?;
    let customer = to_int(&settings.text(FREE_DAYS_CUSTOMER).into());
    if run_now(manager.find(CUSTOMER, customer.into()))?.is_none() {
        return Ok(());
    }
    // The database does not read the format of this date as the original
    // expects it: each record since 2001 is later.
    let year = date("now")?.format("Y").parse().unwrap_or(0);
    let begin = format!("01-01-{}", year - 1);
    let sql = "SELECT t.id FROM kimai2_timesheet t \
               INNER JOIN kimai2_projects p ON p.id = t.project_id \
               WHERE t.user = ? AND p.customer_id = ? AND t.start_time >= ?";
    let rows = database.rows(sql, &php_array![user.id(), customer, begin])?;
    let ids: Vec<i64> = rows.iter().map(|row| number(row, "id")).collect();
    let contract = Contract::load(database, user)?;
    for record in find_by_ids(manager, TIMESHEET, &ids, &[])? {
        let record = Timesheet::from_object(record);
        let Some(begin) = record.begin()? else {
            continue;
        };
        let expected = contract.expected_on(&begin);
        if record.duration()?.unwrap_or_default() != expected {
            let end = modify(&begin, &format!("+{expected} seconds"))?;
            record.set_end(None)?;
            record.set_end(Some(&end))?;
            record.set_duration(Some(expected))?;
            database.store(record.object())?;
        }
    }
    Ok(())
}

/// The id of a stored entity.
pub(crate) fn stored_id(entity: &Value) -> Result<Option<i64>, Thrown> {
    Ok(entity.as_object().map(id_of).transpose()?.flatten())
}
