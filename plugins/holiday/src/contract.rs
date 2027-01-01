//! `Service/UserWorkContract.php` and `Service/AbsenceWorkdayHelper.php`: the
//! days on which a user has to work.

use std::cell::RefCell;
use std::collections::HashMap;

use kimai_rs::user::User;
use kimai_rs::working_time::mode::{WorkingTimeCalculator, calculator_for};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Thrown, Value};

use crate::model::{Absence, DAY, Group, Kind, range_of, year_of};
use crate::store::Store;

/// The parts of the days that are free, by the days.
type FreeDays = HashMap<String, f64>;

/// The contract of a user with the public holidays.
pub(crate) struct Contract<'a> {
    store: Store<'a>,
    user: &'a User,
    calculator: Box<dyn WorkingTimeCalculator + 'a>,
    /// The first and the last day of the contract.
    first: Option<String>,
    last: Option<String>,
    pub(crate) group: Option<Group>,
    /// The public holidays by the years.
    holidays: RefCell<HashMap<i64, FreeDays>>,
}

/// The public holiday group of a user (`getPublicHolidayGroup($user)`).
pub(crate) fn group_of(store: Store<'_>, user: &User) -> Result<Option<Group>, Thrown> {
    match user.preference("public_holiday_group") {
        None | Some("") => Ok(None),
        Some(id) => store.group(to_int(&Value::from(id))),
    }
}

pub(crate) fn is_weekend(day: &DateTimeImmutable) -> bool {
    matches!(day.format("N").as_str(), "6" | "7")
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "A day has at most 86400 seconds"
)]
fn share(seconds: i64, part: f64) -> i64 {
    (seconds as f64 * part).floor() as i64
}

impl<'a> Contract<'a> {
    pub(crate) fn new(store: Store<'a>, user: &'a User) -> Result<Self, Thrown> {
        let day = |name| -> Result<_, Thrown> {
            Ok(user.preference_date(name)?.map(|day| day.format(DAY)))
        };
        Ok(Self {
            store,
            user,
            calculator: calculator_for(user),
            first: day("work_start_day")?,
            last: day("work_last_day")?,
            group: group_of(store, user)?,
            holidays: RefCell::default(),
        })
    }

    /// `hasWorkingTimeConfigured($user)`.
    pub(crate) fn has_hours(&self) -> bool {
        self.user.contract_mode() != "none"
    }

    /// `getExpectedSecondsForDate($user, $date)`. In the original, a time
    /// after midnight of the last day is not in the contract.
    pub(crate) fn expected(&self, day: &DateTimeImmutable) -> i64 {
        let name = day.format(DAY);
        let is_before = self.first.as_ref().is_some_and(|first| name < *first);
        let is_after = self.last.as_ref().is_some_and(|last| name > *last);
        if is_before || is_after {
            return 0;
        }
        self.calculator.work_hours(day)
    }

    fn free_days(&self, group: &Group, year: i64) -> Result<FreeDays, Thrown> {
        let mut days = FreeDays::new();
        for holiday in self.store.holidays_of_year(group.id, year)? {
            let part = if holiday.is_half_day { 0.5 } else { 1.0 };
            let day = days.entry(holiday.date).or_default();
            *day = day.max(part);
        }
        Ok(days)
    }

    /// `publicHolidayPart($user, $date)`.
    fn free_part(&self, day: &DateTimeImmutable) -> Result<f64, Thrown> {
        let Some(group) = &self.group else {
            return Ok(0.0);
        };
        let name = day.format(DAY);
        let year = year_of(&name);
        if !self.holidays.borrow().contains_key(&year) {
            let days = self.free_days(group, year)?;
            self.holidays.borrow_mut().insert(year, days);
        }
        let holidays = self.holidays.borrow();
        let days = holidays.get(&year);
        Ok(days
            .and_then(|days| days.get(&name))
            .copied()
            .unwrap_or_default())
    }

    /// `isAbsenceApplicableDay($user, $date)`: an absence counts on this day.
    pub(crate) fn is_workday(&self, day: &DateTimeImmutable) -> Result<bool, Thrown> {
        Ok(!is_weekend(day) && self.expected(day) > 0 && self.free_part(day)? < 1.0)
    }

    /// `holidaySeconds($user, $date)`.
    pub(crate) fn holiday_seconds(&self, day: &DateTimeImmutable) -> Result<i64, Thrown> {
        Ok(share(self.expected(day), self.free_part(day)?))
    }

    /// `absenceSeconds($user, $absence, $date, $worked)`.
    pub(crate) fn absence_seconds(
        &self,
        absence: &Absence,
        day: &DateTimeImmutable,
        worked: i64,
    ) -> Result<i64, Thrown> {
        if absence.kind == Kind::Other
            && let Some(duration) = absence.duration
        {
            return Ok(duration);
        }
        let target = self.expected(day);
        let mut missing = target - self.holiday_seconds(day)?;
        if absence.kind.is_sickness() {
            missing = (missing - worked).max(0);
        }
        let wanted = if absence.is_half_day {
            target / 2
        } else {
            target
        };
        Ok(wanted.min(missing))
    }

    /// `countDays($absence, $year, $until)`.
    pub(crate) fn count_days(
        &self,
        absence: &Absence,
        year: i64,
        until: Option<&str>,
    ) -> Result<f64, Thrown> {
        let mut days = 0.0;
        for day in absence.days()? {
            let name = day.format(DAY);
            if until.is_some_and(|until| name.as_str() > until) {
                break;
            }
            if year_of(&name) == year && self.is_workday(&day)? {
                days += if absence.is_half_day { 0.5 } else { 1.0 };
            }
        }
        Ok(days)
    }

    /// `applicableRanges($absence)`: the days that count, without the breaks.
    pub(crate) fn ranges(&self, absence: &Absence) -> Result<Vec<[DateTimeImmutable; 2]>, Thrown> {
        let mut ranges: Vec<[DateTimeImmutable; 2]> = Vec::new();
        let mut is_open = false;
        for day in absence.days()? {
            let is_workday = self.is_workday(&day)?;
            match ranges.last_mut() {
                Some([_, end]) if is_open && is_workday => *end = day,
                _ if is_workday => ranges.push([day.clone(), day]),
                _ => {}
            }
            is_open = is_workday;
        }
        Ok(ranges)
    }

    /// `getVacationDaysPerYear($user, $year)`: a part of a year counts by its
    /// complete months.
    pub(crate) fn vacation_days(&self, year: i64) -> f64 {
        let days = self.user.holidays_per_year();
        let [start, end] = range_of(year);
        let covers = |start: &str, end: &str| {
            self.first.as_deref().is_none_or(|first| first <= start)
                && self.last.as_deref().is_none_or(|last| last >= end)
        };
        if days <= 0.0 || covers(&start, &end) {
            return days;
        }
        let months = (1..=12).filter(|month| {
            let length = match month {
                2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            let month = format!("{year:04}-{month:02}");
            covers(&format!("{month}-01"), &format!("{month}-{length}"))
        });
        let months = to_float(&i64::try_from(months.count()).unwrap_or_default().into());
        (days * months / 12.0 * 2.0).ceil() / 2.0
    }
}
