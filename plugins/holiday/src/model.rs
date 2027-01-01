//! `Enum/` and `Entity/`: what the plugin stores.

use kimai_rs::date_time_factory::utc_date;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, Value, php_array};

/// The format of the dates in the database.
pub(crate) const DAY: &str = "Y-m-d";

/// `AbsenceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Vacation,
    Sickness,
    SicknessOfRelative,
    TimeOff,
    Other,
}

impl Kind {
    pub(crate) const ALL: [Self; 5] = [
        Self::Vacation,
        Self::Sickness,
        Self::SicknessOfRelative,
        Self::TimeOff,
        Self::Other,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Vacation => "vacation",
            Self::Sickness => "sickness",
            Self::SicknessOfRelative => "sickness_relative",
            Self::TimeOff => "time_off",
            Self::Other => "other",
        }
    }

    /// `tryFrom($name)`.
    pub(crate) fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub(crate) const fn is_sickness(self) -> bool {
        matches!(self, Self::Sickness | Self::SicknessOfRelative)
    }

    pub(crate) const fn requires_approval(self) -> bool {
        !self.is_sickness()
    }

    pub(crate) fn label(self) -> String {
        format!("holiday.absence.type.{}", self.name())
    }

    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Vacation => "holiday",
            Self::Sickness | Self::SicknessOfRelative => "sickness",
            Self::TimeOff => "time-off",
            Self::Other => "other",
        }
    }
}

/// `AbsenceStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    New,
    Requested,
    Approved,
    Rejected,
}

impl Status {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Requested => "requested",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    pub(crate) fn of(name: &str) -> Option<Self> {
        [Self::New, Self::Requested, Self::Approved, Self::Rejected]
            .into_iter()
            .find(|status| status.name() == name)
    }
}

/// `Absence`. The dates have the format `Y-m-d`.
#[derive(Debug, Clone)]
pub(crate) struct Absence {
    /// Nothing, if it is not stored yet.
    pub(crate) id: Option<i64>,
    pub(crate) user: i64,
    pub(crate) kind: Kind,
    pub(crate) status: Status,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) is_half_day: bool,
    /// The seconds of each day.
    pub(crate) duration: Option<i64>,
    pub(crate) comment: Option<String>,
    pub(crate) approved_by: Option<i64>,
    /// The time in UTC.
    pub(crate) approved_at: Option<String>,
}

impl Absence {
    /// A new absence for one day.
    pub(crate) fn new(user: i64, day: &str) -> Self {
        Self {
            id: None,
            user,
            kind: Kind::Vacation,
            status: Status::New,
            start: day.to_owned(),
            end: day.to_owned(),
            is_half_day: false,
            duration: None,
            comment: None,
            approved_by: None,
            approved_at: None,
        }
    }

    /// `coversDate($date)`.
    pub(crate) fn covers(&self, day: &str) -> bool {
        self.start.as_str() <= day && day <= self.end.as_str()
    }

    /// The days from the first to the last.
    pub(crate) fn days(&self) -> Result<Vec<DateTimeImmutable>, Thrown> {
        days_between(&self.start, &self.end)
    }

    /// The absence as the templates read it. `user` is the entity of the user.
    pub(crate) fn value(&self, user: Value) -> Result<Value, Thrown> {
        Ok(php_array![
            "id" => self.id.map_or(Value::Null, Value::from),
            "user" => user,
            "type" => php_array![
                "value" => self.kind.name(),
                "label" => self.kind.label(),
                "icon" => self.kind.icon(),
            ],
            "status" => php_array!["value" => self.status.name()],
            "startDate" => date_value(&self.start)?,
            "endDate" => date_value(&self.end)?,
            "halfDay" => self.is_half_day,
            "comment" => self.comment.as_deref().map_or(Value::Null, Value::from),
        ]
        .into())
    }
}

/// The days from `start` to `end`.
pub(crate) fn days_between(start: &str, end: &str) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let mut days = Vec::new();
    let mut day = utc_date(start)?;
    while day.format(DAY).as_str() <= end {
        let next = next_day(&day)?;
        days.push(std::mem::replace(&mut day, next));
    }
    Ok(days)
}

pub(crate) fn next_day(day: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    kimai_rs::date_time_factory::modify(day, "+1 day")
}

/// A date for a template or a form, in the time zone of the user.
pub(crate) fn date_value(day: &str) -> Result<Value, Thrown> {
    Ok(Value::new_object(local_date(day)?))
}

/// `new \DateTimeImmutable($text)`.
pub(crate) fn local_date(text: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(text, None)
        .map_err(|error| php2rs_compatibility_tools::date::object::thrown(&error))
}

/// The day of today in the time zone of the user.
pub(crate) fn today() -> String {
    DateTimeImmutable::now().format(DAY)
}

/// The year of today.
pub(crate) fn current_year() -> i64 {
    DateTimeImmutable::now().format("Y").parse().unwrap_or(0)
}

/// The year of a date.
pub(crate) fn year_of(day: &str) -> i64 {
    day.get(..4)
        .and_then(|year| year.parse().ok())
        .unwrap_or_default()
}

/// The first and the last day of a year.
pub(crate) fn range_of(year: i64) -> [String; 2] {
    [format!("{year:04}-01-01"), format!("{year:04}-12-31")]
}

/// `PublicHolidayGroup`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Group {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) country: Option<String>,
    pub(crate) region: Option<String>,
    pub(crate) ics_url: Option<String>,
    pub(crate) ics_from_year: Option<i64>,
}

impl Group {
    /// The address of the calendar, if the group has one.
    pub(crate) fn subscription(&self) -> Option<&str> {
        self.ics_url.as_deref().filter(|url| !url.is_empty())
    }

    pub(crate) fn value(&self) -> Value {
        let text = |text: &Option<String>| text.as_deref().map_or(Value::Null, Value::from);
        php_array![
            "id" => self.id,
            "name" => self.name.as_str(),
            "country" => text(&self.country),
            "region" => text(&self.region),
            "icsUrl" => text(&self.ics_url),
        ]
        .into()
    }
}

/// `PublicHoliday`.
#[derive(Debug, Clone)]
pub(crate) struct Holiday {
    pub(crate) id: i64,
    pub(crate) group: i64,
    pub(crate) date: String,
    pub(crate) name: String,
    pub(crate) is_half_day: bool,
}

impl Holiday {
    pub(crate) fn value(&self) -> Result<Value, Thrown> {
        Ok(php_array![
            "id" => self.id,
            "date" => date_value(&self.date)?,
            "name" => self.name.as_str(),
            "halfDay" => self.is_half_day,
        ]
        .into())
    }
}

/// `ManualBooking`.
#[derive(Debug, Clone)]
pub(crate) struct Booking {
    pub(crate) user: i64,
    pub(crate) amount: Amount,
    pub(crate) date: String,
    pub(crate) comment: String,
}

/// `ManualBookingKind` with its value.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Amount {
    Seconds(i64),
    Days(f64),
}

/// The values of `ManualBookingKind`.
pub(crate) const BOOKING_TIME: &str = "time";
pub(crate) const BOOKING_HOLIDAY: &str = "holiday";
