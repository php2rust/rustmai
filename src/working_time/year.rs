//! `WorkingTimeService::getYear()` and `src/WorkingTime/Model/`: the working
//! times of a user in a year.

use std::collections::HashMap;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use super::mode::calculator_for;
use crate::date_time_factory::{end_of_month, modify, start_of_month, utc_date, year_of};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::USER;
use crate::plugin::plugins;
use crate::twig::object::view_object;
use crate::user::User;

/// Who approved a day, and when.
#[derive(Clone, Debug)]
struct Approval {
    at: DateTimeImmutable,
    /// The user, who can be deleted.
    by: Value,
}

/// `WorkingTime`: the seconds that a user had to work on a day, and those of
/// the records.
#[derive(Clone, Debug, Default)]
pub struct WorkingTime {
    pub expected: i64,
    pub actual: i64,
    approval: Option<Approval>,
}

impl From<&WorkingTime> for Value {
    fn from(time: &WorkingTime) -> Self {
        view_object(
            "App\\Entity\\WorkingTime",
            [
                ("getExpectedTime", time.expected.into()),
                ("getActualTime", time.actual.into()),
            ],
        )
    }
}

/// `DayAddon`: something that a plugin knows about a day, such as a holiday.
#[derive(Clone, Debug)]
pub struct DayAddon {
    /// A translation key.
    pub title: String,
    /// The seconds to add to the time of the records.
    pub duration: i64,
    /// The seconds that the page shows beside the title.
    pub visible_duration: i64,
    /// The name of the icon and of the color.
    pub kind: Option<String>,
    pub billable: bool,
}

impl From<&DayAddon> for Value {
    fn from(addon: &DayAddon) -> Self {
        let kind = addon.kind.as_deref();
        view_object(
            "App\\WorkingTime\\Model\\DayAddon",
            [
                ("getTitle", addon.title.as_str().into()),
                ("getDuration", addon.duration.into()),
                ("getVisibleDuration", addon.visible_duration.into()),
                ("getType", kind.map_or(Self::Null, Self::from)),
                ("isBillable", addon.billable.into()),
            ],
        )
    }
}

/// `Day`.
#[derive(Clone, Debug)]
pub struct Day {
    pub date: DateTimeImmutable,
    pub time: WorkingTime,
    addons: Vec<DayAddon>,
}

impl Day {
    /// `isLocked()`: the day is approved.
    pub const fn is_locked(&self) -> bool {
        self.time.approval.is_some()
    }

    /// `hasAddons()`: a plugin added something, such as a holiday.
    pub const fn has_addons(&self) -> bool {
        !self.addons.is_empty()
    }

    /// The seconds of all addons.
    pub fn addon_time(&self) -> i64 {
        self.addons.iter().map(|addon| addon.duration).sum()
    }

    /// `addAddon($addon)`. The time of an approved day stays.
    pub fn add_addon(&mut self, addon: DayAddon) {
        if !self.is_locked() {
            self.time.actual += addon.duration;
        }
        self.addons.push(addon);
    }
}

impl From<&Day> for Value {
    fn from(day: &Day) -> Self {
        view_object(
            "App\\WorkingTime\\Model\\Day",
            [
                ("getDay", DateTime::object(day.date.clone())),
                ("getWorkingTime", (&day.time).into()),
                ("isLocked", day.is_locked().into()),
                ("hasAddons", day.has_addons().into()),
                (
                    "getAddons",
                    PhpArray::list(day.addons.iter().map(Self::from)).into(),
                ),
            ],
        )
    }
}

/// `Month`.
#[derive(Clone, Debug)]
pub struct Month {
    pub days: Vec<Day>,
}

impl Month {
    /// `getExpectedTime($until)`: the seconds until the given moment.
    pub fn expected_time(&self, until: &DateTimeImmutable) -> i64 {
        let days = self.days.iter().take_while(|day| day.date <= *until);
        days.map(|day| day.time.expected).sum()
    }

    /// `isLocked()`: all days are approved.
    pub fn is_locked(&self) -> bool {
        self.days.iter().all(Day::is_locked)
    }

    /// `getActualTime()`.
    pub fn actual_time(&self) -> i64 {
        self.days.iter().map(|day| day.time.actual).sum()
    }

    /// The object for the template. `getExpectedTime()` has the time until
    /// the given moment.
    fn value(&self, user: &Value, until: &DateTimeImmutable) -> Value {
        let mut times = self.days.iter().map(|day| &day.time);
        let approval = times.find_map(|time| time.approval.as_ref());
        let date = self.days.first().map(|day| day.date.clone());
        view_object(
            "App\\WorkingTime\\Model\\Month",
            [
                ("getUser", user.clone()),
                ("getMonth", date.map_or(Value::Null, DateTime::object)),
                (
                    "getDays",
                    PhpArray::list(self.days.iter().map(Value::from)).into(),
                ),
                ("getExpectedTime", self.expected_time(until).into()),
                ("getActualTime", self.actual_time().into()),
                ("isLocked", self.is_locked().into()),
                (
                    "getLockDate",
                    approval.map_or(Value::Null, |approval| {
                        DateTime::object(approval.at.clone())
                    }),
                ),
                (
                    "getLockedBy",
                    approval.map_or(Value::Null, |approval| approval.by.clone()),
                ),
            ],
        )
    }
}

/// `Year`.
#[derive(Clone, Debug)]
pub struct Year {
    /// The first day.
    pub date: DateTimeImmutable,
    /// From January to December.
    pub months: Vec<Month>,
}

/// The value of a column.
fn column(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// `findForYear($user, $year)`: the stored days, which do not change with the
/// records.
fn stored_days(
    database: &RequestDatabase,
    user: &User,
    year: &str,
) -> Result<HashMap<String, WorkingTime>, Thrown> {
    let rows = database.rows(
        "SELECT date, expected, actual, approved_by, approved_at FROM kimai2_working_times \
         WHERE user_id = ? AND YEAR(date) = ?",
        &php_array![user.id(), year],
    )?;
    let days = rows.iter().map(|row| {
        let approval = match text(&column(row, "approved_at")) {
            Some(at) => {
                let by = match column(row, "approved_by") {
                    Value::Null => None,
                    id => run_now(database.manager()?.find(USER, id))?,
                };
                Some(Approval {
                    at: utc_date(&at)?,
                    by: by.map_or(Value::Null, Value::Object),
                })
            }
            None => None,
        };
        let time = WorkingTime {
            expected: to_int(&column(row, "expected")),
            actual: to_int(&column(row, "actual")),
            approval,
        };
        Ok((text(&column(row, "date")).unwrap_or_default(), time))
    });
    days.collect()
}

/// `getYearStatistics($year, $user)`: the seconds of the records of each day.
fn recorded_days(
    database: &RequestDatabase,
    user: &User,
    year: &DateTimeImmutable,
) -> Result<HashMap<String, i64>, Thrown> {
    let [begin, end] = year_of(year)?.map(|date| date.format("Y-m-d"));
    let rows = database.rows(
        "SELECT DATE(date_tz) AS day, COALESCE(SUM(duration), 0) AS duration FROM kimai2_timesheet \
         WHERE end_time IS NOT NULL AND date_tz BETWEEN ? AND ? AND `user` = ? GROUP BY day",
        &php_array![begin, end, user.id()],
    )?;
    let days = rows.iter().map(|row| {
        let day = text(&column(row, "day")).unwrap_or_default();
        (day, to_int(&column(row, "duration")))
    });
    Ok(days.collect())
}

impl Year {
    /// `getYear($user, $yearDate, $until)`: the days after `until` have no
    /// times. `year` has the time zone of the user.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load(
        database: &RequestDatabase,
        user: &User,
        year: &DateTimeImmutable,
        until: &DateTimeImmutable,
    ) -> Result<Self, Thrown> {
        let mut stored = stored_days(database, user, &year.format("Y"))?;
        let recorded = recorded_days(database, user, year)?;
        let first = user.preference_date("work_start_day")?;
        let last = user.preference_date("work_last_day")?;
        let calculator = calculator_for(user);
        let mut time_of = |date: &DateTimeImmutable| {
            let key = date.format("Y-m-d");
            if let Some(time) = stored.remove(&key) {
                return time;
            }
            if date > until {
                return WorkingTime::default();
            }
            let is_employed = first.as_ref().is_none_or(|first| first <= date)
                && last.as_ref().is_none_or(|last| last >= date);
            WorkingTime {
                expected: if is_employed {
                    calculator.work_hours(date)
                } else {
                    0
                },
                actual: recorded.get(&key).copied().unwrap_or_default(),
                approval: None,
            }
        };

        let mut months = Vec::new();
        let mut month = year_of(year)?[0].clone();
        for _ in 0..12 {
            let (mut date, end) = (start_of_month(&month)?, end_of_month(&month)?);
            let mut days = Vec::new();
            while date <= end {
                let next = modify(&date, "+1 day")?;
                days.push(Day {
                    time: time_of(&date),
                    date,
                    addons: Vec::new(),
                });
                date = next;
            }
            months.push(Month { days });
            month = modify(&month, "+1 month")?;
        }
        let mut year = Self {
            date: year.clone(),
            months,
        };
        for plugin in plugins() {
            plugin.change_working_times(database, user, &mut year, until)?;
        }
        Ok(year)
    }

    /// The object for the template, with the times until the given moment.
    pub fn value(&self, user: &Value, until: &DateTimeImmutable) -> Value {
        let months = self.months.iter().map(|month| month.value(user, until));
        view_object(
            "App\\WorkingTime\\Model\\Year",
            [
                ("getYear", DateTime::object(self.date.clone())),
                ("getUser", user.clone()),
                ("getMonths", PhpArray::list(months).into()),
            ],
        )
    }
}
