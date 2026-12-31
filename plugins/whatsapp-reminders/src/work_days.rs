//! `Reminder/WorkDays.php`: the last working day of a user without time.

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::text;
use kimai_rs::repository::timesheet_statistic::duration;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::NONE;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::Thrown;

use crate::settings::WEEKDAYS;

/// A longer absence has no missing day behind it.
const BACK: i64 = 7;

/// The days of one user.
pub(crate) struct WorkDays<'a> {
    pub(crate) services: &'a Services,
    pub(crate) user: &'a User,
    /// The records of the user that run.
    pub(crate) running: &'a [Timesheet],
}

impl WorkDays<'_> {
    /// `missing($today)`: on a working day, the last working day before it,
    /// when nothing was recorded on it.
    pub(crate) fn missing(
        &self,
        today: &DateTimeImmutable,
    ) -> Result<Option<DateTimeImmutable>, Thrown> {
        if !self.is_expected(today)? {
            return Ok(None);
        }
        for back in 1..=BACK {
            let day = modify(today, &format!("-{back} days"))?;
            if self.is_expected(&day)? {
                return Ok((!self.has_time(&day)?).then_some(day));
            }
        }
        Ok(None)
    }

    fn is_expected(&self, day: &DateTimeImmutable) -> Result<bool, Thrown> {
        if self.user.contract_mode() == NONE {
            let weekdays = text(&self.services.configuration.find(WEEKDAYS)).unwrap_or_default();
            let name = day.format("l").to_lowercase();
            return Ok(weekdays.split(',').any(|weekday| weekday == name));
        }
        // The plugins add their holidays and absences to a whole year.
        let year = Year::load(&self.services.database, self.user, day, day)?;
        let date = day.format("Y-m-d");
        let mut days = year.months.iter().flat_map(|month| &month.days);
        let known = days.find(|known| known.date.format("Y-m-d") == date);
        Ok(known.is_some_and(|known| known.time.expected > 0 && !known.has_addons()))
    }

    fn has_time(&self, day: &DateTimeImmutable) -> Result<bool, Thrown> {
        let at = |hour, minute, second| {
            let time = day.set_time(hour, minute, second, 0);
            time.map_err(|error| thrown(&error))
        };
        let range = Some((at(0, 0, 0)?, at(23, 59, 59)?));
        let manager = self.services.database.manager()?;
        if duration(manager, &range, Some(self.user.id()))? > 0 {
            return Ok(true);
        }
        // A timer that still runs has no duration yet.
        let date = day.format("Y-m-d");
        for record in self.running {
            if record
                .begin()?
                .is_some_and(|begin| begin.format("Y-m-d") == date)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
