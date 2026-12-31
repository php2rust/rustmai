//! `TimeEditor/Period.php`: the day, week or month of the time editor, in the
//! time zone and with the first day of the week of the person.

use kimai_rs::date_time_factory::{
    DateTimeFactory, end_of_day, end_of_month, modify, start_of_day, start_of_month,
};
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};

const DATE: &str = "Y-m-d";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Day,
    Week,
    Month,
}

impl View {
    /// An unknown name is the week.
    fn of(name: &str) -> Self {
        match name {
            "day" => Self::Day,
            "month" => Self::Month,
            _ => Self::Week,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

pub(crate) struct Period {
    view: View,
    date: DateTimeImmutable,
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: DateTimeImmutable,
}

/// The day of a text. PHP makes 3 March of 31 February, but the page does not
/// accept such a date.
fn day_of(text: &str, zone: &DateTimeZone) -> Option<DateTimeImmutable> {
    let day = DateTimeImmutable::create_from_format("!Y-m-d", text, Some(zone));
    day.ok().filter(|day| day.format(DATE) == text)
}

impl Period {
    pub(crate) fn new(
        dates: &DateTimeFactory,
        zone: &DateTimeZone,
        view: &str,
        date: &str,
    ) -> Result<Self, Thrown> {
        let view = View::of(view);
        let date = match day_of(date, zone) {
            Some(day) => day,
            None => dates.date("today")?,
        };
        let (begin, end) = match view {
            View::Day => (date.clone(), date.clone()),
            View::Week => (dates.start_of_week(&date)?, dates.end_of_week(&date)?),
            View::Month => (start_of_month(&date)?, end_of_month(&date)?),
        };
        Ok(Self {
            view,
            date,
            begin: start_of_day(&begin)?,
            end: end_of_day(&end)?,
        })
    }

    /// `days()`: the dates of the period.
    fn days(&self) -> Result<PhpArray, Thrown> {
        let mut days = Vec::new();
        let mut day = self.begin.clone();
        while day <= self.end {
            days.push(Value::from(day.format(DATE)));
            day = modify(&day, "+1 day")?;
        }
        Ok(PhpArray::list(days))
    }

    /// `shift($step)`: from the first day of a month, because one month after
    /// 31 January is in March.
    fn shift(&self, step: &str) -> Result<Value, Thrown> {
        let from = if self.view == View::Month {
            &self.begin
        } else {
            &self.date
        };
        let day = modify(from, &format!("{step} {}", self.view.name()))?;
        Ok(day.format(DATE).into())
    }

    /// The period as the templates read it.
    pub(crate) fn value(&self) -> Result<Value, Thrown> {
        let date = |date: &DateTimeImmutable| DateTime::object(date.clone());
        let fields = [
            ("view", self.view.name().into()),
            ("date", date(&self.date)),
            ("begin", date(&self.begin)),
            ("end", date(&self.end)),
            ("previous", self.shift("-1")?),
            ("next", self.shift("+1")?),
            ("days", self.days()?.into()),
        ];
        let class = "KimaiPlugin\\WsTimesheetBundle\\TimeEditor\\Period";
        Ok(view_object(class, fields))
    }
}
