//! `Model/Period.php`: some days, both ends included.

use kimai_rs::date_time_factory::{modify, start_of_day};
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Thrown, Value};

const DAY: &str = "Y-m-d";
/// The program reads each year of a period for each user. PHP stops after 30
/// seconds, long before the end of a longer period.
const MAX_YEARS: i64 = 100;
/// The last day is before the first one.
pub(crate) const ORDER: &str = "The start date must be before the end date.";

pub(crate) struct Period {
    pub(crate) from: DateTimeImmutable,
    pub(crate) to: DateTimeImmutable,
}

impl Period {
    /// `create($from, $to)` for days in the right order.
    fn new(from: &DateTimeImmutable, to: &DateTimeImmutable) -> Result<Self, Thrown> {
        Ok(Self {
            from: start_of_day(from)?,
            to: start_of_day(to)?,
        })
    }

    /// `fromStrings($from, $to, $timezone)`: nothing when a text is not a day.
    pub(crate) fn of_texts(
        from: &str,
        to: &str,
        zone: &DateTimeZone,
    ) -> Result<Option<Self>, Thrown> {
        let day = |text: &str| {
            let day = DateTimeImmutable::create_from_format("!Y-m-d", text, Some(zone));
            // PHP makes the first of March of 31 February.
            day.ok().filter(|day| day.format(DAY) == text)
        };
        let (Some(from), Some(to)) = (day(from), day(to)) else {
            return Ok(None);
        };
        if from > to {
            return Err(Thrown::new("InvalidArgumentException", ORDER, 0));
        }
        let period = Self::new(&from, &to)?;
        let [first, last] = period.years();
        Ok(Some(period).filter(|_| last - first < MAX_YEARS))
    }

    /// The first and the last calendar year.
    pub(crate) fn years(&self) -> [i64; 2] {
        [&self.from, &self.to].map(|day| to_int(&day.format("Y").into()))
    }

    /// `lastWeek($today)`: Monday to Sunday.
    pub(crate) fn last_week(today: &DateTimeImmutable) -> Result<Self, Thrown> {
        let monday = modify(&modify(today, "monday this week")?, "-7 days")?;
        Self::new(&monday, &modify(&monday, "+6 days")?)
    }

    /// `lastMonth($today)`.
    pub(crate) fn last_month(today: &DateTimeImmutable) -> Result<Self, Thrown> {
        let first = modify(today, "first day of last month")?;
        Self::new(&first, &modify(&first, "last day of this month")?)
    }

    /// From a day to yesterday, if a day is over since then.
    fn until_yesterday(today: &DateTimeImmutable, first: &str) -> Result<Option<Self>, Thrown> {
        let first = modify(today, first)?;
        let yesterday = modify(today, "-1 day")?;
        if yesterday < first {
            return Ok(None);
        }
        Self::new(&first, &yesterday).map(Some)
    }

    /// `thisWeekToYesterday($today)`.
    pub(crate) fn this_week(today: &DateTimeImmutable) -> Result<Option<Self>, Thrown> {
        Self::until_yesterday(today, "monday this week")
    }

    /// `thisMonthToYesterday($today)`.
    pub(crate) fn this_month(today: &DateTimeImmutable) -> Result<Option<Self>, Thrown> {
        Self::until_yesterday(today, "first day of this month")
    }

    /// The first and the last day, as `Y-m-d`.
    pub(crate) fn days(&self) -> [String; 2] {
        [self.from.format(DAY), self.to.format(DAY)]
    }

    /// `getLabel()`.
    pub(crate) fn label(&self) -> String {
        let [from, to] = [&self.from, &self.to].map(|day| day.format("d/m/Y"));
        format!("{from} – {to}")
    }

    /// The period as the templates read it.
    pub(crate) fn value(&self) -> Value {
        let date = |date: &DateTimeImmutable| DateTime::object(date.clone());
        let fields = [("from", date(&self.from)), ("to", date(&self.to))];
        view_object("KimaiPlugin\\MissingHoursBundle\\Model\\Period", fields)
    }
}
