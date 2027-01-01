//! `Service/Week.php` and `Service/DateFormatter.php`: the weeks, which begin
//! on Monday.

use kimai_rs::date_time_factory::{DateTimeFactory, modify, start_of_day, utc_date};
use kimai_rs::format::date_short;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;

/// `Y-m-d`.
pub(crate) const DAY: &str = "Y-m-d";
const WEEK_SECONDS: i64 = 7 * 86400;

/// `new \DateTimeZone($user->getTimezone())`.
pub(crate) fn zone_of(user: &User) -> Result<DateTimeZone, Thrown> {
    DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))
}

/// `new \DateTimeImmutable('today', $timezone)`.
pub(crate) fn today(user: &User) -> Result<DateTimeImmutable, Thrown> {
    DateTimeFactory::for_user(user)?.date("today")
}

/// `monday($date)`: the first day of the week.
pub(crate) fn monday(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let days = to_int(&date.format("N").into()) - 1;
    modify(&start_of_day(date)?, &format!("-{days} days"))
}

/// `current($timezone)`.
pub(crate) fn current(user: &User) -> Result<DateTimeImmutable, Thrown> {
    monday(&today(user)?)
}

/// `parse($value, $timezone)`: the Monday of the week with a day.
pub(crate) fn parse(text: &str, user: &User) -> Result<Option<DateTimeImmutable>, Thrown> {
    let zone = zone_of(user)?;
    let day = DateTimeImmutable::create_from_format("!Y-m-d", text, Some(&zone));
    let day = day.ok().filter(|day| day.format(DAY) == text);
    day.as_ref().map(monday).transpose()
}

/// The number of weeks from a Monday to another one.
pub(crate) fn weeks_between(
    first: &DateTimeImmutable,
    last: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let seconds =
        |day: &DateTimeImmutable| Ok::<_, Thrown>(utc_date(&day.format(DAY))?.get_timestamp());
    Ok((seconds(last)? - seconds(first)?) / WEEK_SECONDS)
}

/// The dates in the formats of a user.
pub(crate) struct Dates {
    locale: String,
}

impl Dates {
    pub(crate) fn of(user: &User) -> Self {
        Self {
            locale: user.locale().to_owned(),
        }
    }

    /// `date($date)`.
    pub(crate) fn date(&self, date: &DateTimeImmutable) -> Result<String, Thrown> {
        date_short(&self.locale, &date.get_timezone().get_name(), date)
    }

    /// `range($firstMonday, $lastMonday)`: until the Sunday of the last week.
    pub(crate) fn range(
        &self,
        first: &DateTimeImmutable,
        last: &DateTimeImmutable,
    ) -> Result<String, Thrown> {
        let sunday = modify(last, "+6 days")?;
        Ok(format!("{} – {}", self.date(first)?, self.date(&sunday)?))
    }

    /// `week($monday)`.
    pub(crate) fn week(&self, monday: &DateTimeImmutable) -> Result<String, Thrown> {
        self.range(monday, monday)
    }
}
