//! `Service/HoursTotals.php`: the hours of today, of a week, and of its month
//! and its year.

use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, modify, start_of_month};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::repository::timesheet_statistic::duration;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};

use crate::period::DAY;
use crate::routes::{USER_MONTH, USER_WEEK, USER_YEAR, USERS_MONTH, USERS_WEEK, USERS_YEAR};

/// `create($viewer, $user, $day)`: the hours of a user or of all users, with
/// the reports that show them.
pub(crate) fn totals(
    database: &RequestDatabase,
    dates: &DateTimeFactory,
    user: Option<i64>,
    day: Option<&DateTimeImmutable>,
) -> Result<PhpArray, Thrown> {
    let now = dates.date("now")?;
    let week = dates.start_of_week(day.unwrap_or(&now))?;
    let month = start_of_month(&week)?;
    let year = modify(&week, "first day of january 00:00:00")?;
    let [week_route, month_route, year_route] = match user {
        Some(_) => [USER_WEEK, USER_MONTH, USER_YEAR],
        None => [USERS_WEEK, USERS_MONTH, USERS_YEAR],
    };
    let manager = database.manager()?;
    let total = |begin, end, route: &str, date: &DateTimeImmutable| {
        Ok::<_, Thrown>(php_array![
            "duration" => duration(manager, &Some((begin, end)), user)?,
            "route" => route,
            "date" => date.format(DAY),
        ])
    };
    let today = [dates.date("00:00:00")?, dates.date("23:59:59")?];
    let [midnight, last] = today;
    let week_end = dates.end_of_week(&week)?;
    let year_end = modify(&week, "last day of december 23:59:59")?;
    Ok(php_array![
        "today" => total(midnight, last, week_route, &now)?,
        "week" => total(week.clone(), week_end, week_route, &week)?,
        "month" => total(month.clone(), end_of_month(&week)?, month_route, &month)?,
        "year" => total(year.clone(), year_end, year_route, &year)?,
        // Kimai has no financial year any more.
        "financialYear" => false,
    ])
}
