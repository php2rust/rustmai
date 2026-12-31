//! `Service/AbsenceStore.php`: the two tables of the plugin.

use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::model::{Kind, kind};
use crate::people::Person;

/// The characters that `trim()` removes.
pub(crate) const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
pub(crate) const DAY: &str = "Y-m-d";
const MAX_DAYS: i64 = 366;
const DAY_SECONDS: i64 = 86400;
const MAX_HOURS: f64 = 24.0;
const COLUMNS: &str = "id, user_id, date, type, full_day, hours, comment, source";

/// A day when nobody works, or when all work half of the day.
#[derive(Clone)]
pub(crate) struct Holiday {
    pub(crate) id: i64,
    /// `Y-m-d`.
    pub(crate) date: String,
    pub(crate) name: String,
    pub(crate) is_half_day: bool,
}

impl Holiday {
    /// The key of the text for the working times and for the table of a month.
    pub(crate) const fn title(&self) -> &'static str {
        if self.is_half_day {
            "absences.holiday.addon_half_day"
        } else {
            "absences.holiday.addon"
        }
    }

    pub(crate) fn value(&self) -> PhpArray {
        php_array![
            "id" => self.id,
            "name" => self.name.as_str(),
            "half_day" => self.is_half_day,
        ]
    }
}

/// A day, or some hours of it, when a user does not work.
pub(crate) struct Absence {
    pub(crate) id: i64,
    pub(crate) user: i64,
    /// `Y-m-d`.
    pub(crate) date: String,
    pub(crate) kind: String,
    /// Nothing for a full day.
    pub(crate) hours: Option<f64>,
    pub(crate) comment: Option<String>,
    pub(crate) source: String,
}

fn column(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

fn column_text(row: &PhpArray, name: &str) -> String {
    text(&column(row, name)).unwrap_or_default()
}

impl Absence {
    fn of(row: &PhpArray) -> Self {
        let is_full_day = column(row, "full_day").is_truthy();
        Self {
            id: to_int(&column(row, "id")),
            user: to_int(&column(row, "user_id")),
            date: column_text(row, "date"),
            kind: column_text(row, "type"),
            hours: (!is_full_day).then(|| to_float(&column(row, "hours"))),
            comment: text(&column(row, "comment")),
            source: column_text(row, "source"),
        }
    }
}

/// `holidaysBetween($from, $to)`, by the date. The days are `Y-m-d`.
pub(crate) fn holidays_between(
    database: &RequestDatabase,
    [from, to]: &[String; 2],
) -> Result<Vec<Holiday>, Thrown> {
    let rows = database.rows(
        "SELECT id, date, name, half_day FROM kimai2_absences_holidays \
         WHERE date BETWEEN ? AND ? ORDER BY date",
        &php_array![from.as_str(), to.as_str()],
    )?;
    let holidays = rows.iter().map(|row| Holiday {
        id: to_int(&column(row, "id")),
        date: column_text(row, "date"),
        name: column_text(row, "name"),
        is_half_day: column(row, "half_day").is_truthy(),
    });
    Ok(holidays.collect())
}

/// `saveHoliday($date, $name, $halfDay)`: a day has one holiday.
pub(crate) fn save_holiday(
    database: &RequestDatabase,
    date: &str,
    name: &str,
    is_half_day: bool,
) -> Result<(), Thrown> {
    let statement = "INSERT INTO kimai2_absences_holidays (date, name, half_day, created_at) \
                     VALUES (?, ?, ?, NOW()) \
                     ON DUPLICATE KEY UPDATE name = VALUES(name), half_day = VALUES(half_day)";
    let values = php_array![date, name, i64::from(is_half_day)];
    database.execute(statement, &values).map(drop)
}

pub(crate) fn delete_holiday(database: &RequestDatabase, id: i64) -> Result<(), Thrown> {
    let statement = "DELETE FROM kimai2_absences_holidays WHERE id = ?";
    database.execute(statement, &php_array![id]).map(drop)
}

/// `absencesBetween($from, $to, $userIds, $types)`. All types are selected when
/// `kinds` is empty.
pub(crate) fn absences_between(
    database: &RequestDatabase,
    [from, to]: &[String; 2],
    users: &[i64],
    kinds: &[&Kind],
) -> Result<Vec<Absence>, Thrown> {
    if users.is_empty() {
        return Ok(Vec::new());
    }
    let marks = |count| vec!["?"; count].join(", ");
    let kinds_condition = if kinds.is_empty() {
        String::new()
    } else {
        format!(" AND type IN ({})", marks(kinds.len()))
    };
    let statement = format!(
        "SELECT {COLUMNS} FROM kimai2_absences WHERE date BETWEEN ? AND ? \
         AND user_id IN ({}){kinds_condition} ORDER BY date, user_id, type",
        marks(users.len())
    );
    let days = [from, to].map(|day| Value::from(day.as_str()));
    let users = users.iter().map(|id| Value::Int(*id));
    let kinds = kinds.iter().map(|kind| Value::from(kind.name));
    let values = PhpArray::list(days.into_iter().chain(users).chain(kinds));
    let rows = database.rows(&statement, &values)?;
    Ok(rows.iter().map(Absence::of).collect())
}

/// `find($id)`.
pub(crate) fn find(database: &RequestDatabase, id: i64) -> Result<Option<Absence>, Thrown> {
    let statement = format!("SELECT {COLUMNS} FROM kimai2_absences WHERE id = ?");
    let rows = database.rows(&statement, &php_array![id])?;
    Ok(rows.first().map(Absence::of))
}

pub(crate) fn delete(database: &RequestDatabase, id: i64) -> Result<(), Thrown> {
    let statement = "DELETE FROM kimai2_absences WHERE id = ?";
    database.execute(statement, &php_array![id]).map(drop)
}

/// The absence that a user sent, for each day from the first to the last one.
pub(crate) struct Range {
    pub(crate) kind: String,
    /// `Y-m-d`.
    pub(crate) days: [String; 2],
    /// Nothing for full days.
    pub(crate) hours: Option<f64>,
    pub(crate) comment: String,
}

/// A translation key and the name of a holiday for it.
pub(crate) type Reason = (&'static str, Option<String>);

/// The days that have the absence now, and those that did not get it.
#[derive(Default)]
pub(crate) struct Saved {
    pub(crate) days: Vec<String>,
    pub(crate) skipped: Vec<(String, Reason)>,
}

impl Range {
    /// Why the values are not valid: a translation key.
    fn error(&self, [first, last]: &[DateTimeImmutable; 2]) -> Option<&'static str> {
        let days = (last.get_timestamp() - first.get_timestamp()) / DAY_SECONDS;
        let has_wrong_hours = |hours: f64| hours <= 0.0 || hours > MAX_HOURS;
        [
            (kind(&self.kind).is_none(), "absences.error.invalid_type"),
            (days < 0, "absences.error.range_order"),
            (days > MAX_DAYS, "absences.error.range_too_long"),
            (
                self.hours.is_some_and(has_wrong_hours),
                "absences.error.hours_range",
            ),
        ]
        .into_iter()
        .find_map(|(is_wrong, error)| is_wrong.then_some(error))
    }

    /// `saveRange()`: a row for each day when the user works. A second absence
    /// of the same type replaces the first one. The inner error is a
    /// translation key.
    pub(crate) fn save(
        &self,
        database: &RequestDatabase,
        person: &Person,
        actor: i64,
    ) -> Result<Result<Saved, &'static str>, Thrown> {
        // The time zone has no effect on the days.
        let days = [utc_date(&self.days[0])?, utc_date(&self.days[1])?];
        if let Some(error) = self.error(&days) {
            return Ok(Err(error));
        }
        let holidays = holidays_between(database, &self.days)?;
        let manager = database.manager()?;
        run_now(manager.begin_transaction())?;
        match self.save_days(database, person, actor, &days, &holidays) {
            Ok(saved) => {
                run_now(manager.commit())?;
                Ok(Ok(saved))
            }
            Err(error) => {
                run_now(manager.rollback())?;
                Err(error)
            }
        }
    }

    fn save_days(
        &self,
        database: &RequestDatabase,
        person: &Person,
        actor: i64,
        [first, last]: &[DateTimeImmutable; 2],
        holidays: &[Holiday],
    ) -> Result<Saved, Thrown> {
        const STATEMENT: &str = "INSERT INTO kimai2_absences (user_id, date, type, full_day, \
             hours, comment, source, created_by_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, 'manual', ?, NOW(), NOW()) \
             ON DUPLICATE KEY UPDATE full_day = VALUES(full_day), hours = VALUES(hours), \
             comment = VALUES(comment), updated_at = NOW()";
        let comment = self.comment.trim_matches(BLANKS);
        let comment = (!comment.is_empty()).then_some(comment);
        let hours = self.hours.map(|hours| round(hours, 2));
        let mut saved = Saved::default();
        let mut day = first.clone();
        while day <= *last {
            let date = day.format(DAY);
            let holiday = holidays.iter().find(|holiday| holiday.date == date);
            if person.seconds_on(&day) == 0 {
                let reason = ("absences.skipped.not_working", None);
                saved.skipped.push((date, reason));
            } else if let Some(holiday) = holiday.filter(|holiday| !holiday.is_half_day) {
                let reason = ("absences.skipped.holiday", Some(holiday.name.clone()));
                saved.skipped.push((date, reason));
            } else {
                let values = php_array![
                    person.id,
                    date.as_str(),
                    self.kind.as_str(),
                    i64::from(hours.is_none()),
                    hours.map_or(Value::Null, Value::from),
                    comment.map_or(Value::Null, Value::from),
                    actor,
                ];
                database.execute(STATEMENT, &values)?;
                saved.days.push(date);
            }
            day = modify(&day, "+1 day")?;
        }
        Ok(saved)
    }
}
