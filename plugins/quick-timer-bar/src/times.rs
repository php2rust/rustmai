//! `Service/TimeInput.php`: the times that the user writes.

use inline_edit::trim;
use kimai_rs::locales::is_24_hour;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::regex::{MatchError, Pcre, PcreError};
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;

/// `9:45`, `9.45 pm`, `9 h 45`, `9` or `9p`.
const PATTERN: &[u8] = br"/^(\d{1,2})(?:\s*[:.,h ]\s*(\d{2}))?\s*(?:([ap])\.?\s*m?\.?)?$/i";
/// `945` or `1430`.
const DIGITS: &[u8] = br"/^(\d{1,2})(\d{2})\s*(?:([ap])\.?\s*m?\.?)?$/i";

/// How a time is written.
pub(crate) struct Format {
    pub(crate) php: &'static str,
    /// For the script of the field.
    pub(crate) script: &'static str,
}

/// `getFormats($locale)`.
pub(crate) fn format(locale: &str) -> Format {
    if is_24_hour(locale) {
        return Format {
            php: "H:i",
            script: "HH:mm",
        };
    }
    Format {
        php: "g:i A",
        script: "h:mm A",
    }
}

fn wrong_pattern(error: &PcreError) -> Thrown {
    Thrown::new("RuntimeException", error.to_string(), 0)
}

fn no_match(error: &MatchError) -> Thrown {
    Thrown::new("RuntimeException", error.to_string(), 0)
}

/// `parse($value, $day)`: the time on this day, or nothing for a text that is
/// not a time.
pub(crate) fn parse(
    value: &str,
    day: &DateTimeImmutable,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let value = trim(value);
    for pattern in [DIGITS, PATTERN] {
        let pattern = Pcre::new(pattern).map_err(|error| wrong_pattern(&error))?;
        let groups = pattern.captures_from(value.as_bytes(), 0);
        let Some(groups) = groups.map_err(|error| no_match(&error))? else {
            continue;
        };
        let group = |number: usize| {
            let (start, end) = (*groups.get(number)?)?;
            value.get(start..end)
        };
        let number = |number| group(number).map_or(0, |text| to_int(&text.into()));
        let (mut hour, minute) = (number(1), number(2));
        if let Some(half) = group(3).filter(|half| !half.is_empty()) {
            if !(1..=12).contains(&hour) {
                return Ok(None);
            }
            hour = hour % 12
                + if half.eq_ignore_ascii_case("p") {
                    12
                } else {
                    0
                };
        }
        if hour > 23 || minute > 59 {
            return Ok(None);
        }
        let time = day.set_time(hour, minute, 0, 0);
        return time.map(Some).map_err(|error| thrown(&error));
    }
    Ok(None)
}

/// The begin of this day in a time zone.
pub(crate) fn today(zone: &DateTimeZone) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new("today", Some(zone)).map_err(|error| thrown(&error))
}

/// `parseDay($date, $timezone)`: without a date, today.
pub(crate) fn parse_day(
    date: &str,
    zone: &DateTimeZone,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    if date.is_empty() {
        return today(zone).map(Some);
    }
    Ok(DateTimeImmutable::create_from_format("!Y-m-d", date, Some(zone)).ok())
}
