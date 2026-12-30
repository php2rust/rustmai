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
use crate::twig::object::view_object;
use crate::user::User;

/// Who approved a day, and when.
#[derive(Clone, Debug)]
struct Approval {
    at: DateTimeImmutable,
    /// The user, who can be deleted.
    by: Value,
}

/// `WorkingTime`: the time that a user had to work on a day, and the time of
/// the records.
#[derive(Clone, Debug, Default)]
struct WorkingTime {
    expected: i64,
    actual: i64,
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

/// `Day`.
struct Day {
    date: DateTimeImmutable,
    time: WorkingTime,
}

impl From<&Day> for Value {
    fn from(day: &Day) -> Self {
        view_object(
            "App\\WorkingTime\\Model\\Day",
            [
                ("getDay", DateTime::object(day.date.clone())),
                ("getWorkingTime", (&day.time).into()),
                // Only extensions add something to a day.
                ("hasAddons", false.into()),
                ("getAddons", PhpArray::new().into()),
            ],
        )
    }
}

/// `Month`.
struct Month {
    days: Vec<Day>,
}

impl Month {
    /// The object for the template. `getExpectedTime()` has the time until
    /// the given moment.
    fn value(&self, until: &DateTimeImmutable) -> Value {
        let times = || self.days.iter().map(|day| &day.time);
        let expected = self.days.iter().take_while(|day| day.date <= *until);
        let approval = times().find_map(|time| time.approval.as_ref());
        let date = self.days.first().map(|day| day.date.clone());
        view_object(
            "App\\WorkingTime\\Model\\Month",
            [
                ("getMonth", date.map_or(Value::Null, DateTime::object)),
                (
                    "getDays",
                    PhpArray::list(self.days.iter().map(Value::from)).into(),
                ),
                (
                    "getExpectedTime",
                    expected.map(|day| day.time.expected).sum::<i64>().into(),
                ),
                (
                    "getActualTime",
                    times().map(|time| time.actual).sum::<i64>().into(),
                ),
                (
                    "isLocked",
                    times().all(|time| time.approval.is_some()).into(),
                ),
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
pub struct Year {
    months: Vec<Month>,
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
                });
                date = next;
            }
            months.push(Month { days });
            month = modify(&month, "+1 month")?;
        }
        Ok(Self { months })
    }

    /// The object for the template, with the times until the given moment.
    pub fn value(&self, until: &DateTimeImmutable) -> Value {
        let months = self.months.iter().map(|month| month.value(until));
        view_object(
            "App\\WorkingTime\\Model\\Year",
            [("getMonths", PhpArray::list(months).into())],
        )
    }
}
