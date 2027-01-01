//! The expected and the actual time of a user: a part of
//! `Repository/ApprovalRepository.php`, with
//! `Repository/ApprovalWorkdayHistoryRepository.php` and
//! `Repository/ApprovalOvertimeHistoryRepository.php`.

use kimai_rs::date_time_factory::{end_of_day, in_utc, modify};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::repository::timesheet_statistic;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::calculator_for;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

/// The days of the week, which are also the columns of the table.
pub(crate) const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
/// The format of the dates in the database.
pub(crate) const DAY: &str = "Y-m-d";

/// `new DateTime($text)`.
pub(crate) fn date(text: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(text, None).map_err(|error| thrown(&error))
}

/// A field of a row.
pub(crate) fn field<'a>(row: &'a PhpArray, name: &str) -> &'a Value {
    row.get(&Key::from(name)).unwrap_or(&Value::Null)
}

pub(crate) fn number(row: &PhpArray, name: &str) -> i64 {
    to_int(field(row, name))
}

pub(crate) fn string(row: &PhpArray, name: &str) -> String {
    text(field(row, name)).unwrap_or_default()
}

/// Earlier hours of a contract.
#[derive(Debug)]
struct Hours {
    valid_till: String,
    days: [i64; 7],
}

/// The days of one user with the time that they have to work.
pub(crate) struct Contract<'a> {
    user: &'a User,
    history: Vec<Hours>,
}

impl<'a> Contract<'a> {
    pub(crate) fn load(database: &RequestDatabase, user: &'a User) -> Result<Self, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_approval_workday_history WHERE user_id = ? \
                   ORDER BY valid_till, id DESC";
        let rows = database.rows(sql, &php_array![user.id()])?;
        let history = rows.iter().map(|row| Hours {
            valid_till: string(row, "valid_till"),
            days: DAYS.map(|day| number(row, day)),
        });
        Ok(Self {
            user,
            history: history.collect(),
        })
    }

    /// `getExpectTimeForDate($date, $user, 0)`.
    pub(crate) fn expected_on(&self, day: &DateTimeImmutable) -> i64 {
        let name = day.format(DAY);
        match self.history.iter().find(|hours| hours.valid_till >= name) {
            // Monday is the day 1.
            Some(hours) => {
                let number = day.format("N").parse().unwrap_or(1);
                hours.days.into_iter().nth(number - 1).unwrap_or_default()
            }
            None => calculator_for(self.user).work_hours(day),
        }
    }

    /// `calculateExpectedDurationByUserAndDate($user, $begin, $end)`.
    pub(crate) fn expected(
        &self,
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
    ) -> Result<i64, Thrown> {
        let (mut day, mut sum) = (begin.clone(), 0);
        while day <= *end {
            sum += self.expected_on(&day);
            day = modify(&day, "+1 day")?;
        }
        Ok(sum)
    }
}

/// `getExpectedActualDurations()`.
#[derive(Debug, Clone)]
pub(crate) struct Durations {
    pub(crate) expected: i64,
    pub(crate) actual: i64,
    pub(crate) overtime: i64,
    pub(crate) correction: i64,
    end: String,
}

/// `formatDuration($duration)`.
fn clock(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let minutes = seconds.abs() / 60;
    format!("{sign}{}:{:02}", minutes / 60, minutes % 60)
}

impl From<&Durations> for Value {
    fn from(durations: &Durations) -> Self {
        php_array![
            "expectedDuration" => durations.expected,
            "actualDuration" => durations.actual,
            "overtime" => durations.overtime,
            "overtimeFormatted" => clock(durations.overtime),
            "manualAdoption" => durations.correction,
            "endDay" => durations.end.as_str(),
        ]
        .into()
    }
}

/// `getOvertimeCorrectionForUserByStardEndDate($user, $begin, $end)`.
fn correction(
    database: &RequestDatabase,
    user: i64,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let sql = "SELECT SUM(duration) AS duration FROM kimai2_ext_approval_overtime_history \
               WHERE user_id = ? AND apply_date >= ? AND apply_date <= ?";
    let rows = database.rows(sql, &php_array![user, in_utc(begin)?, in_utc(end)?])?;
    Ok(rows.first().map_or(0, |row| number(row, "duration")))
}

/// `getExpectedActualDurations($user, $begin, $end, $additional)`.
pub(crate) fn durations(
    database: &RequestDatabase,
    contract: &Contract<'_>,
    [begin, end]: [&DateTimeImmutable; 2],
    additional: i64,
) -> Result<Durations, Thrown> {
    let user = contract.user.id();
    let expected = contract.expected(begin, end)?;
    let range = Some((begin.clone(), end.clone()));
    let actual = timesheet_statistic::duration(database.manager()?, &range, Some(user))?;
    let correction = correction(database, user, begin, end)?;
    Ok(Durations {
        expected,
        actual,
        overtime: actual - expected + correction + additional,
        correction,
        end: end.format(DAY),
    })
}

/// `getExpectedActualDurationsForYear($user, $end)`: nothing before the first
/// submitted week.
pub(crate) fn durations_of_year(
    database: &RequestDatabase,
    user: &User,
    end: &DateTimeImmutable,
) -> Result<Option<Durations>, Thrown> {
    let sql = "SELECT MIN(start_date) AS start_date FROM kimai2_ext_approval WHERE user_id = ?";
    let rows = database.rows(sql, &php_array![user.id()])?;
    let first = rows.first().and_then(|row| text(field(row, "start_date")));
    let Some(first) = first else {
        return Ok(None);
    };
    let year = date(&end.format("Y-01-01"))?;
    let first = date(&first)?;
    let begin = if first < year { year.clone() } else { first };
    let before = correction(database, user.id(), &year, &modify(&begin, "-1 day")?)?;
    let contract = Contract::load(database, user)?;
    durations(database, &contract, [&begin, &end_of_day(end)?], before).map(Some)
}
