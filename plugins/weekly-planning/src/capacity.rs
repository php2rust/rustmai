//! `Service/CapacityCalculator.php`: the hours that a user can work in a week.

use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::user::User;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;

use crate::hours::from_seconds;
use crate::scope::Person;
use crate::week::DAY;

/// The mode of a user without a contract.
const NO_CONTRACT: &str = "none";
const DAY_PREFERENCES: [&str; 7] = [
    "work_monday",
    "work_tuesday",
    "work_wednesday",
    "work_thursday",
    "work_friday",
    "work_saturday",
    "work_sunday",
];

/// `forWeek($user, $monday)`: the hours of the contract without the absences.
/// For a user without a contract, those of the preferences count.
pub(crate) fn of_week(
    database: &RequestDatabase,
    person: &Person,
    monday: &DateTimeImmutable,
) -> Result<f64, Thrown> {
    let user = User::from_entity(&person.entity)?;
    if user.contract_mode() == NO_CONTRACT {
        let days = DAY_PREFERENCES.iter();
        let days = days.map(|day| user.preference(day).map_or(0, |time| to_int(&time.into())));
        return Ok(from_seconds(days.sum()));
    }
    let (first, last) = (monday.format(DAY), modify(monday, "+6 days")?.format(DAY));
    let dates = DateTimeFactory::for_user(&user)?;
    let until = dates.date(&format!("{last} 23:59:59"))?;
    let year_of = |day: &str| to_int(&day.get(..4).unwrap_or_default().into());
    let mut seconds = 0;
    for year in year_of(&first)..=year_of(&last) {
        let start = dates.date(&format!("{year:04}-01-01 00:00:00"))?;
        let year = Year::load(database, &user, &start, &until)?;
        for day in year.months.iter().flat_map(|month| &month.days) {
            let date = day.date.format(DAY);
            if (&first..=&last).contains(&&date) {
                // A holiday already has less time. An absence is time that
                // counts as work.
                seconds += (day.time.expected - day.addon_time()).max(0);
            }
        }
    }
    Ok(from_seconds(seconds))
}
