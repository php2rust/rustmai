//! `Service/VacationAccount.php`: the vacation days of a user.

use kimai_rs::date_time_factory::{modify, utc_date};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::contract::Contract;
use crate::model::{Absence, DAY, Kind, date_value, range_of};
use crate::settings::Settings;
use crate::store::Store;

/// The vacation of a year.
#[derive(Debug, Clone)]
pub(crate) struct Account {
    pub(crate) used: f64,
    entitlement: f64,
    carried: f64,
    expired: f64,
    /// The last day on which the days of the last year are valid.
    carried_until: Option<String>,
}

impl Account {
    fn balance(&self) -> f64 {
        self.entitlement - self.used
    }

    pub(crate) fn value(&self) -> Result<PhpArray, Thrown> {
        let until = self.carried_until.as_deref().map(date_value).transpose()?;
        Ok(php_array![
            "vacationUsed" => self.used,
            "vacationEntitlement" => self.entitlement,
            "vacationBalance" => self.balance(),
            "vacationCarried" => self.carried,
            "vacationExpired" => self.expired,
            "vacationCarriedUntil" => until.unwrap_or(Value::Null),
        ])
    }
}

/// Calculates the vacation of one user.
pub(crate) struct Vacation<'a> {
    pub(crate) store: Store<'a>,
    pub(crate) settings: &'a Settings,
    pub(crate) contract: &'a Contract<'a>,
    pub(crate) user: i64,
}

impl Vacation<'_> {
    /// `forYear($user, $year, $today)`. Each year needs the year before it, if
    /// that has data.
    pub(crate) fn of_year(&self, year: i64, today: &str) -> Result<Account, Thrown> {
        let first = self.settings.carry_over_from().unwrap_or(year).min(year);
        // The original goes back from the year to the last one without data.
        let mut start = year;
        while start > first && self.has_data(start - 1)? {
            start -= 1;
        }
        let mut carried = 0.0;
        for earlier in start..year {
            let [next, _] = range_of(earlier + 1);
            let left = self.account(earlier, carried, &next)?.balance().max(0.0);
            carried = match self.settings.carry_over_days() {
                Some(most) => left.min(to_float(&most.into())),
                None => left,
            };
        }
        self.account(year, carried, today)
    }

    fn account(&self, year: i64, carried: f64, today: &str) -> Result<Account, Thrown> {
        let [start, end] = range_of(year);
        let absences = self.store.approved(self.user, &start, &end)?;
        let carried_until = if carried > 0.0 {
            self.deadline(year)?
        } else {
            None
        };
        let expired = if let Some(until) = carried_until.as_deref().filter(|until| today > *until) {
            let booked = self.store.booked_days(self.user, &start, until)?;
            let booked_off = (-booked).max(0.0);
            let taken = self.count(&absences, year, Some(until))?;
            (carried - taken - booked_off).max(0.0)
        } else {
            0.0
        };
        let booked = self.store.booked_days(self.user, &start, &end)?;
        Ok(Account {
            used: self.count(&absences, year, None)?,
            entitlement: self.contract.vacation_days(year) + booked + carried - expired,
            carried,
            expired,
            carried_until,
        })
    }

    /// `hasData($user, $year)`.
    fn has_data(&self, year: i64) -> Result<bool, Thrown> {
        let [start, end] = range_of(year);
        Ok(!self.store.worked(self.user, &start, &end)?.is_empty()
            || !self.store.approved(self.user, &start, &end)?.is_empty()
            || self.store.has_bookings(self.user, &start, &end)?)
    }

    /// `deadline($year)`: the last day of the month in the settings.
    fn deadline(&self, year: i64) -> Result<Option<String>, Thrown> {
        let Some(month) = self.settings.carry_over_month() else {
            return Ok(None);
        };
        let month = utc_date(&format!("{year:04}-{month:02}-01"))?;
        let day = modify(&month, "last day of this month")?;
        Ok(Some(day.format(DAY)))
    }

    /// `countVacation($absences, $year, $until)`.
    fn count(&self, absences: &[Absence], year: i64, until: Option<&str>) -> Result<f64, Thrown> {
        let vacation = absences
            .iter()
            .filter(|absence| absence.kind == Kind::Vacation);
        let mut days = 0.0;
        for absence in vacation {
            days += self.contract.count_days(absence, year, until)?;
        }
        Ok(days)
    }
}
