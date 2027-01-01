//! `src/Timesheet/DateTimeFactory.php`: the dates of a user.

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateError, DateTimeImmutable, DateTimeZone, date_parse};
use php2rs_compatibility_tools::value::{Thrown, Value};

use crate::user::User;

/// Gives the dates around one moment, in the time zone of a user.
#[derive(Debug, Clone)]
pub struct DateTimeFactory {
    now: DateTimeImmutable,
    starts_on_sunday: bool,
}

/// An error of a date as the exception that PHP throws.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn exception(error: DateError) -> Thrown {
    thrown(&error)
}

/// The number that `format()` gives.
fn number(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

impl DateTimeFactory {
    /// The factory for a moment, whose time zone counts.
    pub const fn new(now: DateTimeImmutable, starts_on_sunday: bool) -> Self {
        Self {
            now,
            starts_on_sunday,
        }
    }

    /// The factory for now in a time zone.
    pub fn in_zone(zone: &DateTimeZone, starts_on_sunday: bool) -> Self {
        Self::new(
            DateTimeImmutable::now().set_timezone(zone),
            starts_on_sunday,
        )
    }

    /// `createByUser($user)`.
    ///
    /// # Errors
    ///
    /// The time zone of the user does not exist.
    pub fn for_user(user: &User) -> Result<Self, Thrown> {
        let zone = DateTimeZone::new(user.timezone()).map_err(exception)?;
        let starts_on_sunday = user.first_day_of_week() == "sunday";
        Ok(Self::in_zone(&zone, starts_on_sunday))
    }

    /// `createDateTime($text)`: a date that a text describes from now.
    ///
    /// # Errors
    ///
    /// The text is not valid.
    pub fn date(&self, text: &str) -> Result<DateTimeImmutable, Thrown> {
        // `modify()` refuses an empty text, which is now.
        if text.is_empty() {
            return Ok(self.now.clone());
        }
        // `modify()` keeps the time and the zone, also when the text has a date
        // or a zone, such as the letter of a military zone.
        let parts = date_parse(text);
        let has_date = parts.year.is_some() && parts.month.is_some() && parts.day.is_some();
        if has_date || parts.zone.is_some() {
            return DateTimeImmutable::new(text, Some(&self.now.get_timezone())).map_err(exception);
        }
        self.now.modify(text).map_err(exception)
    }

    /// `getStartOfWeek($date)`.
    ///
    /// # Errors
    ///
    /// The date is out of range.
    pub fn start_of_week(&self, date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
        let is_sunday = number(date, "N") == 7;
        if !self.starts_on_sunday {
            return day_of_week(date, 1).and_then(|day| start_of_day(&day));
        }
        // The week of ISO 8601 ends with the Sunday that starts this week.
        let week = if is_sunday {
            date.clone()
        } else {
            date.modify("-1 week").map_err(exception)?
        };
        day_of_week(&week, 7).and_then(|day| start_of_day(&day))
    }

    /// `getEndOfWeek($date)`.
    ///
    /// # Errors
    ///
    /// The date is out of range.
    pub fn end_of_week(&self, date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
        if !self.starts_on_sunday {
            return day_of_week(date, 7).and_then(|day| end_of_day(&day));
        }
        let week = if number(date, "N") == 7 {
            date.modify("+1 week").map_err(exception)?
        } else {
            date.clone()
        };
        day_of_week(&week, 6).and_then(|day| end_of_day(&day))
    }

    /// `createStartOfYear()`.
    ///
    /// # Errors
    ///
    /// The date is out of range.
    pub fn start_of_year(&self) -> Result<DateTimeImmutable, Thrown> {
        self.date("first day of january 00:00:00")
    }
}

/// `createStartOfYear($date)` and `createEndOfYear($date)`.
///
/// # Errors
///
/// The date is out of range.
pub fn year_of(date: &DateTimeImmutable) -> Result<[DateTimeImmutable; 2], Thrown> {
    let begin = modify(date, "first day of january 00:00:00")?;
    let end = modify(date, "last day of december 23:59:59")?;
    Ok([begin, end])
}

/// `setISODate()` for another day of the same week.
fn day_of_week(date: &DateTimeImmutable, day: i64) -> Result<DateTimeImmutable, Thrown> {
    date.set_iso_date(number(date, "o"), number(date, "W"), day)
        .map_err(exception)
}

/// `new \DateTimeImmutable($text, new \DateTimeZone('UTC'))`.
///
/// # Errors
///
/// The text is not a date.
pub fn utc_date(text: &str) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new("UTC").map_err(exception)?;
    let now = DateTimeImmutable::now().set_timezone(&zone);
    DateTimeFactory::new(now, false).date(text)
}

/// `$date->setTime(0, 0, 0)`.
///
/// # Errors
///
/// The date is out of range.
pub fn start_of_day(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    date.set_time(0, 0, 0, 0).map_err(exception)
}

/// `$date->setTime(23, 59, 59)`.
///
/// # Errors
///
/// The date is out of range.
pub fn end_of_day(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    date.set_time(23, 59, 59, 0).map_err(exception)
}

/// `getStartOfMonth($date)`.
///
/// # Errors
///
/// The date is out of range.
pub fn start_of_month(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let first = date.modify("first day of this month").map_err(exception)?;
    start_of_day(&first)
}

/// `getEndOfMonth($date)`.
///
/// # Errors
///
/// The date is out of range.
pub fn end_of_month(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let last = date.modify("last day of this month").map_err(exception)?;
    end_of_day(&last)
}

/// `$date->modify($modifier)`.
///
/// # Errors
///
/// The text is not valid.
pub fn modify(date: &DateTimeImmutable, modifier: &str) -> Result<DateTimeImmutable, Thrown> {
    date.modify(modifier).map_err(exception)
}

/// A date as the database has it.
///
/// # Errors
///
/// The date is out of range.
pub fn in_utc(date: &DateTimeImmutable) -> Result<Value, Thrown> {
    let utc = DateTimeZone::new("UTC").map_err(exception)?;
    Ok(Value::from(date.set_timezone(&utc).format("Y-m-d H:i:s")))
}
