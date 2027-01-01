//! `Domain/Period.php`: a week, a month or other days.

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Thrown;

use super::units::{key, midnight};

/// `PeriodKind`. A range of days is used like a week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeriodKind {
    Days,
    Month,
}

/// The first and the last day at midnight.
#[derive(Debug, Clone)]
pub(crate) struct Period {
    pub(crate) kind: PeriodKind,
    pub(crate) from: DateTimeImmutable,
    pub(crate) to: DateTimeImmutable,
}

/// Midnight of today in a time zone.
pub(crate) fn today(zone: &DateTimeZone) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new("today", Some(zone)).map_err(|error| thrown(&error))
}

/// The Monday of a week.
pub(crate) fn monday_of(
    [year, week]: [i64; 2],
    zone: &DateTimeZone,
) -> Result<DateTimeImmutable, Thrown> {
    let date = today(zone)?.set_iso_date(year, week, 1);
    midnight(&date.map_err(|error| thrown(&error))?)
}

impl Period {
    /// `week($isoYear, $isoWeek, $zone)`.
    pub(crate) fn week(week: [i64; 2], zone: &DateTimeZone) -> Result<Self, Thrown> {
        let from = monday_of(week, zone)?;
        Ok(Self {
            kind: PeriodKind::Days,
            to: modify(&from, "+6 days")?,
            from,
        })
    }

    /// `month($year, $month, $zone)`.
    pub(crate) fn month([year, month]: [i64; 2], zone: &DateTimeZone) -> Result<Self, Thrown> {
        let first = today(zone)?.set_date(year, month, 1);
        let from = midnight(&first.map_err(|error| thrown(&error))?)?;
        Ok(Self {
            kind: PeriodKind::Month,
            to: modify(&from, "last day of this month")?,
            from,
        })
    }

    /// `range($from, $to)`. The last day is not before the first.
    pub(crate) fn range(from: &DateTimeImmutable, to: &DateTimeImmutable) -> Result<Self, Thrown> {
        Ok(Self {
            kind: PeriodKind::Days,
            from: midnight(from)?,
            to: midnight(to)?,
        })
    }

    /// `endExclusive()`.
    pub(crate) fn end(&self) -> Result<DateTimeImmutable, Thrown> {
        modify(&self.to, "+1 day")
    }

    /// `contains($date)`.
    pub(crate) fn contains(&self, date: &DateTimeImmutable) -> bool {
        self.contains_key(&key(date))
    }

    fn contains_key(&self, day: &str) -> bool {
        key(&self.from).as_str() <= day && day <= key(&self.to).as_str()
    }

    /// `day($key)`: a day of this period.
    pub(crate) fn day(&self, day: &str) -> Option<DateTimeImmutable> {
        let zone = self.from.get_timezone();
        let date = DateTimeImmutable::create_from_format("!Y-m-d", day, Some(&zone)).ok()?;
        (key(&date) == day && self.contains_key(day)).then_some(date)
    }
}
