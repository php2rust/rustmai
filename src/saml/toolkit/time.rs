//! `src/Saml2/Utils.php` of php-saml: `parseTime2SAML()` and
//! `parseSAML2Time()`.

use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};

use super::SamlError;

const SECONDS_PER_DAY: i64 = 86_400;

/// `parseTime2SAML($time)`: a time stamp as the text of a message.
pub fn to_text(timestamp: i64) -> String {
    let zone = DateTimeZone::new("UTC").ok();
    DateTimeImmutable::new(&format!("@{timestamp}"), zone.as_ref()).map_or_else(
        |_| String::new(),
        |date| format!("{}T{}Z", date.format("Y-m-d"), date.format("H:i:s")),
    )
}

/// `parseSAML2Time($time)`: the time stamp of a text such as
/// `2026-12-31T23:59:59.999Z`; `None` for an empty text.
///
/// # Errors
///
/// The text has another form.
pub fn parse(text: &str) -> Result<Option<i64>, SamlError> {
    if super::is_empty(text) {
        return Ok(None);
    }
    let error = || {
        SamlError::new(format!(
            "Invalid SAML2 timestamp passed to parseSAML2Time: {text}"
        ))
    };
    let (date, fraction) = text
        .strip_suffix('Z')
        .ok_or_else(error)?
        .split_at_checked(19)
        .ok_or_else(error)?;
    let digits = fraction.strip_prefix('.');
    let is_fraction = |digits: &str| !digits.is_empty() && is_digits(digits);
    if !fraction.is_empty() && !digits.is_some_and(is_fraction) {
        return Err(error());
    }
    let mut numbers = [0; 6];
    let mut rest = date;
    let parts = [(4, "-"), (2, "-"), (2, "T"), (2, ":"), (2, ":"), (2, "")];
    for (number, (length, separator)) in numbers.iter_mut().zip(parts) {
        let (part, next) = rest.split_at_checked(length).ok_or_else(error)?;
        if !is_digits(part) {
            return Err(error());
        }
        *number = part.parse().map_err(|_| error())?;
        rest = next.strip_prefix(separator).ok_or_else(error)?;
    }
    let [year, month, day, hour, minute, second] = numbers;
    let days = days_before(year, month) + day - 1;
    Ok(Some(
        days * SECONDS_PER_DAY + hour * 3_600 + minute * 60 + second,
    ))
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The days from 1970 to the first day of a month, as `gmmktime()` counts
/// them: month 13 is January of the next year. A year below 100 is not a full
/// one: 0 to 69 are in this century.
fn days_before(year: i64, month: i64) -> i64 {
    let year = match year {
        0..=69 => year + 2_000,
        70..=100 => year + 1_900,
        _ => year,
    };
    // The year starts in March, so that a leap day is the last one.
    let months = year * 12 + month - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let era = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let days = year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5;
    era * 146_097 + days - 719_468
}
