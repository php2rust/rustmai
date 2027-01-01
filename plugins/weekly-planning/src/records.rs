//! `Service/ActualHours.php`: the time of the records. A record that runs does
//! not count, and each record has the day of its own time zone.

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, php_array};

use crate::scope::{column_number, column_text};
use crate::week::DAY;

/// `byProjectForUser($userId, $from, $to)`: each project with its seconds. The
/// largest time is first.
pub(crate) fn by_project(
    database: &RequestDatabase,
    user: i64,
    [from, to]: &[DateTimeImmutable; 2],
) -> Result<Vec<(i64, i64)>, Thrown> {
    let rows = database.rows(
        "SELECT t.project_id, SUM(t.duration) AS seconds FROM kimai2_timesheet t \
         WHERE t.user = ? AND t.end_time IS NOT NULL AND t.date_tz BETWEEN ? AND ? \
         GROUP BY t.project_id ORDER BY seconds DESC",
        &php_array![user, from.format(DAY), to.format(DAY)],
    )?;
    let projects = rows.iter().map(|row| {
        (
            column_number(row, "project_id"),
            column_number(row, "seconds"),
        )
    });
    Ok(projects.collect())
}

/// The time of a user for a project in a week.
pub(crate) struct Recorded {
    /// The Monday, as `Y-m-d`.
    pub(crate) week: String,
    pub(crate) user: i64,
    pub(crate) project: i64,
    pub(crate) seconds: i64,
}

/// `byWeekUserProject($firstMonday, $lastMonday)`.
pub(crate) fn by_week(
    database: &RequestDatabase,
    [first, last]: &[DateTimeImmutable; 2],
) -> Result<Vec<Recorded>, Thrown> {
    let rows = database.rows(
        "SELECT DATE_SUB(t.date_tz, INTERVAL WEEKDAY(t.date_tz) DAY) AS week, \
         t.user AS user_id, t.project_id, SUM(t.duration) AS seconds FROM kimai2_timesheet t \
         WHERE t.end_time IS NOT NULL AND t.date_tz BETWEEN ? AND ? \
         GROUP BY week, t.user, t.project_id",
        &php_array![first.format(DAY), modify(last, "+6 days")?.format(DAY)],
    )?;
    let records = rows.iter().map(|row| Recorded {
        week: column_text(row, "week"),
        user: column_number(row, "user_id"),
        project: column_number(row, "project_id"),
        seconds: column_number(row, "seconds"),
    });
    Ok(records.collect())
}
