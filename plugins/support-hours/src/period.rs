//! `Model/Period.php`: some calendar days, both ends included.

use kimai_rs::date_time_factory::{modify, start_of_day};
use kimai_rs::format::date_formatter;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::intl_format::IntlDateFormatter;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};

const DAY: &str = "Y-m-d";
const MONTH: &str = "Y-m";
/// The first day is after the last one.
pub(crate) const ORDER: &str = "The start date must not be after the end date.";

pub(crate) struct Period {
    from: DateTimeImmutable,
    to: DateTimeImmutable,
    is_month: bool,
}

/// A date of a text in this format. PHP makes the first of March of 31
/// February, so the text must be that of the date.
fn date(text: &str, format: &str, zone: &DateTimeZone) -> Option<DateTimeImmutable> {
    let date = DateTimeImmutable::create_from_format(&format!("!{format}"), text, Some(zone));
    date.ok().filter(|date| date.format(format) == text)
}

impl Period {
    /// `month($anyDayInMonth)`.
    fn month(day: &DateTimeImmutable) -> Result<Self, Thrown> {
        let first = start_of_day(&modify(day, "first day of this month")?)?;
        Ok(Self {
            to: modify(&first, "last day of this month")?,
            from: first,
            is_month: true,
        })
    }

    /// `lastMonth($today)`.
    pub(crate) fn last_month(today: &DateTimeImmutable) -> Result<Self, Thrown> {
        Self::month(&modify(today, "first day of last month")?)
    }

    /// `fromMonthString($month, $timezone)`: nothing for a wrong text.
    pub(crate) fn of_month(month: &str, zone: &DateTimeZone) -> Result<Option<Self>, Thrown> {
        let day = date(month, MONTH, zone);
        day.as_ref().map(Self::month).transpose()
    }

    /// `fromStrings($from, $to, $timezone)`: nothing for a wrong text, and an
    /// error for the wrong order.
    pub(crate) fn of_days(
        from: &str,
        to: &str,
        zone: &DateTimeZone,
    ) -> Result<Option<Self>, Thrown> {
        let (Some(from), Some(to)) = (date(from, DAY, zone), date(to, DAY, zone)) else {
            return Ok(None);
        };
        if from > to {
            return Err(Thrown::new("InvalidArgumentException", ORDER, 0));
        }
        let last = modify(&from, "last day of this month")?;
        let is_month = from.format("d") == "01" && to.format(DAY) == last.format(DAY);
        Ok(Some(Self { from, to, is_month }))
    }

    /// The first and the last day, as `Y-m-d`.
    pub(crate) fn days(&self) -> [String; 2] {
        [self.from.format(DAY), self.to.format(DAY)]
    }

    /// `getLabel($locale)`: the name of the month, or the two days.
    pub(crate) fn label(&self, locale: &str) -> Result<String, Thrown> {
        if self.is_month {
            let zone = self.from.get_timezone().get_name();
            let month = shown(&date_formatter(locale, &zone, "LLLL yyyy")?, &self.from)?;
            let mut letters = month.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            return Ok(first.chain(letters.clone()).collect());
        }
        let [from, to] = [&self.from, &self.to].map(|day| medium(day, locale));
        Ok(format!("{} – {}", from?, to?))
    }

    /// `getSlug($locale)`: the period in the name of a file.
    pub(crate) fn slug(&self, locale: &str) -> Result<String, Thrown> {
        if self.is_month {
            return Ok(self.label(locale)?.replace(' ', "_"));
        }
        let [from, to] = self.days();
        Ok(format!("{from}_to_{to}"))
    }

    /// `exportQuery($period, …)`: the parameters of an address.
    pub(crate) fn query(&self) -> PhpArray {
        if self.is_month {
            return php_array!["month" => self.from.format(MONTH)];
        }
        let [from, to] = self.days();
        php_array!["from" => from, "to" => to]
    }

    /// The period as the template reads it.
    pub(crate) fn value(&self) -> PhpArray {
        php_array![
            "from" => DateTime::object(self.from.clone()),
            "to" => DateTime::object(self.to.clone()),
            "wholeMonth" => self.is_month,
        ]
    }
}

fn shown(formatter: &IntlDateFormatter, date: &DateTimeImmutable) -> Result<String, Thrown> {
    let text = formatter.format_datetime(date);
    text.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
}

/// A day in the usual form of the locale.
fn medium(day: &DateTimeImmutable, locale: &str) -> Result<String, Thrown> {
    let formatter = IntlDateFormatter::new(
        Some(locale),
        IntlDateFormatter::MEDIUM,
        IntlDateFormatter::NONE,
        Some(&day.get_timezone().get_name()),
        None,
        None,
    );
    let formatter =
        formatter.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))?;
    shown(&formatter, day)
}
