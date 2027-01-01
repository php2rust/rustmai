//! `Service/QuarterPeriod.php` and `Service/PeriodNavigator.php`: quarters,
//! and the periods before and after another one.

use kimai_rs::date_time_factory::{DateTimeFactory, end_of_day, modify, start_of_day, utc_date};
use kimai_rs::form::date_range::link_text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};

/// `Y-m-d`.
pub(crate) const DAY: &str = "Y-m-d";
/// The name of the period in a link.
pub(crate) const DATE_RANGE: &str = "daterange";
const DAY_SECONDS: i64 = 86400;
/// The most days that a chart shows one by one.
const MOST_DAYS: i64 = 62;

/// A part of a date as a number.
pub(crate) fn part(date: &DateTimeImmutable, format: &str) -> i64 {
    to_int(&date.format(format).into())
}

/// `getNumber($date)`.
pub(crate) fn quarter_number(date: &DateTimeImmutable) -> i64 {
    (part(date, "n") - 1) / 3 + 1
}

/// `getStart($date)`: the first moment of the quarter.
pub(crate) fn quarter_start(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let month = (quarter_number(date) - 1) * 3 + 1;
    let first = date.set_date(part(date, "Y"), month, 1);
    start_of_day(&first.map_err(|error| thrown(&error))?)
}

/// `getEnd($date)`: the last moment of the quarter.
pub(crate) fn quarter_end(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    end_of_day(&modify(&quarter_start(date)?, "+3 months -1 day")?)
}

/// The days from the first to the last one.
#[derive(Debug, Clone)]
pub(crate) struct Days {
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: DateTimeImmutable,
}

impl Days {
    /// `toDays($begin, $end)`: the days of two dates in the time zone of the
    /// user.
    pub(crate) fn of(
        dates: &DateTimeFactory,
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
    ) -> Result<Self, Thrown> {
        Ok(Self {
            begin: dates.date(&begin.format(DAY))?,
            end: dates.date(&end.format(DAY))?,
        })
    }

    /// The number of days.
    pub(crate) fn count(&self) -> Result<i64, Thrown> {
        let seconds = |date: &DateTimeImmutable| {
            Ok::<_, Thrown>(utc_date(&date.format(DAY))?.get_timestamp())
        };
        let seconds = seconds(&self.end)? - seconds(&self.begin)?;
        Ok(seconds.abs() / DAY_SECONDS + 1)
    }

    /// `isPerMonth($begin, $end)`: too many days for a chart.
    pub(crate) fn is_per_month(&self) -> Result<bool, Thrown> {
        Ok(self.count()? > MOST_DAYS)
    }

    /// `shift($begin, $end, $direction)`: the period before (`-`) or after
    /// (`+`) this one. Whole years and months stay whole.
    fn shifted(&self, sign: char) -> Result<Self, Thrown> {
        let (begin, end) = (&self.begin, &self.end);
        let years = part(end, "Y") - part(begin, "Y");
        let steps = if begin.format("m-d") == "01-01" && end.format("m-d") == "12-31" {
            Some((years + 1, "years"))
        } else if begin.format("d") == "01" && end.format("d") == end.format("t") {
            Some((years * 12 + part(end, "n") - part(begin, "n") + 1, "months"))
        } else {
            None
        };
        if let Some((count, unit)) = steps {
            let begin = modify(begin, &format!("{sign}{count} {unit}"))?;
            let end = modify(&begin, &format!("+{count} {unit} -1 day"))?;
            return Ok(Self { begin, end });
        }
        let days = format!("{sign}{} days", self.count()?);
        Ok(Self {
            begin: modify(begin, &days)?,
            end: modify(end, &days)?,
        })
    }

    /// `getQueries($parameters, $begin, $end)`: the query of the page for the
    /// period before and for the one after this one.
    pub(crate) fn neighbors(&self, query: &PhpArray) -> Result<[PhpArray; 2], Thrown> {
        let link = |sign| {
            let days = self.shifted(sign)?;
            let mut query = query.clone();
            query.insert(DATE_RANGE, link_text(&days.begin, &days.end).into());
            Ok::<_, Thrown>(query)
        };
        Ok([link('-')?, link('+')?])
    }
}
