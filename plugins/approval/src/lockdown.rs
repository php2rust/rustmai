//! `Repository/LockdownRepository.php`: a user cannot change the records of
//! the weeks that they submitted.

use kimai_rs::date_time_factory::{end_of_day, modify};
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::user::entity::set_preference;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Thrown;

use crate::people::{self, Team};
use crate::status::NOT_SUBMITTED;
use crate::week::{Week, Weeks};
use crate::work::DAY;

const TIME: &str = "Y-m-d H:i:s";

/// `getOldestNotSubmittedDate($weeks, $user)`: the Sunday before the first
/// open week, or that after the last week.
fn last_closed_day(weeks: &[Week], user: &User) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let date = |day: &str| DateTimeImmutable::new(day, Some(&zone)).map_err(|error| thrown(&error));
    if let Some(open) = weeks.iter().find(|week| week.status == NOT_SUBMITTED) {
        return modify(&date(&open.start)?, "previous sunday");
    }
    let today = || DateTimeImmutable::now().format(DAY);
    let last = weeks.last().map_or_else(today, |week| week.start.clone());
    modify(&date(&last)?, "next sunday")
}

/// `updateLockWeek($approval)` for the user of an approval.
pub(crate) fn update(services: &Services, weeks: &Weeks<'_>, user: i64) -> Result<(), Thrown> {
    let Some(entity) = people::find(services, user)? else {
        return Ok(());
    };
    let user = User::from_entity(&entity)?;
    let mut end = last_closed_day(&weeks.all(std::slice::from_ref(&user))?, &user)?;
    for team in Team::all(&entity)? {
        if !team.is_led_by(user.id())? {
            continue;
        }
        for member in &team.users {
            let member = User::from_entity(member)?;
            let submitted = weeks.submitted(std::slice::from_ref(&member), None)?;
            let other = last_closed_day(&submitted, &member)?;
            if other < end {
                end = other;
            }
        }
    }
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let now = DateTimeImmutable::now().set_timezone(&zone);
    let grace = if end > now { now } else { end_of_day(&end)? };
    for (name, value) in [
        ("lockdown_period_start", "0000-01-01 00:00:01".to_owned()),
        ("lockdown_period_end", end_of_day(&end)?.format(TIME)),
        ("lockdown_period_timezone", user.timezone().to_owned()),
        ("lockdown_grace_period", grace.format(TIME)),
    ] {
        set_preference(&entity, name, Some(&value))?;
    }
    services.database.store(&entity)
}
