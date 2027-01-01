//! `Domain/StaggeredShoot.php`: the Sundays and holidays without a surcharge.

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use super::names::DayCategory;
use super::units::{WEEK_WORKDAYS, number};

/// Epiphany, the Assumption of Mary and All Saints' Day.
const FIXED_HOLIDAYS: [&str; 3] = ["01-06", "08-15", "11-01"];
/// From Easter Sunday to Corpus Christi.
const CORPUS_CHRISTI: &str = "-60 days";

/// `waives($category, $date, $dayNumber)`.
pub(super) fn waives(
    category: DayCategory,
    date: &DateTimeImmutable,
    day: i64,
) -> Result<bool, Thrown> {
    match category {
        DayCategory::Sunday => Ok(day <= WEEK_WORKDAYS),
        DayCategory::Holiday if day <= WEEK_WORKDAYS => is_listed_holiday(date),
        _ => Ok(false),
    }
}

fn is_listed_holiday(date: &DateTimeImmutable) -> Result<bool, Thrown> {
    if FIXED_HOLIDAYS.contains(&date.format("m-d").as_str()) {
        return Ok(true);
    }
    let easter = modify(date, CORPUS_CHRISTI)?;
    Ok(easter.format("n-j") == easter_sunday(number(date, "Y")))
}

/// Easter Sunday of the Gregorian calendar, as `month-day`.
fn easter_sunday(year: i64) -> String {
    let (golden, century, rest) = (year % 19, year / 100, year % 100);
    let g = (century - (century + 8) / 25 + 1) / 3;
    let h = (19 * golden + century - century / 4 - g + 15) % 30;
    let l = (32 + 2 * (century % 4) + 2 * (rest / 4) - h - rest % 4) % 7;
    let m = (golden + 11 * h + 22 * l) / 451;
    let day = h + l - 7 * m + 114;
    format!("{}-{}", day / 31, day % 31 + 1)
}
