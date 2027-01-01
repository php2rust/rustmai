//! `Domain/Units.php` and `Domain/Format.php`: money, percentages and times,
//! all stored as integers.

use kimai_rs::date_time_factory::start_of_day;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::intl_format::NumberFormatter;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::numeric::round;

pub(crate) const SECONDS_PER_MINUTE: i64 = 60;
pub(crate) const MINUTES_PER_HOUR: i64 = 60;
pub(crate) const BASIS_POINTS: i64 = 10_000;
pub(crate) const WEEK_WORKDAYS: i64 = 5;

/// The currency of a project whose customer has none.
pub(crate) const CURRENCY: &str = "EUR";

/// The format of the days in the database and in the keys of the pages.
pub(crate) const DAY: &str = "Y-m-d";

/// An integer as PHP converts it to a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also converts the integer to a float"
)]
pub(crate) const fn float(number: i64) -> f64 {
    number as f64
}

/// `(int) round($number)`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "PHP also converts the rounded number to an integer"
)]
pub(crate) fn rounded(number: f64) -> i64 {
    round(number, 0) as i64
}

/// `Units::amount($cents)`.
pub(crate) const fn amount(cents: i64) -> f64 {
    float(cents) / 100.0
}

/// `Units::cents($amount)`.
pub(crate) fn cents(amount: f64) -> i64 {
    rounded(amount * 100.0)
}

/// `Units::percent($basisPoints)`.
pub(crate) const fn percent(basis_points: i64) -> f64 {
    float(basis_points) / 100.0
}

/// `Units::basisPoints($percent)`.
pub(crate) fn basis_points(percent: f64) -> i64 {
    rounded(percent * 100.0)
}

/// The seconds of a number of minutes.
pub(crate) const fn seconds(minutes: i64) -> i64 {
    minutes * SECONDS_PER_MINUTE
}

/// `intdiv(2 * $numerator + $denominator, 2 * $denominator)`.
pub(crate) const fn half_up(numerator: i64, denominator: i64) -> i64 {
    (2 * numerator + denominator) / (2 * denominator)
}

/// `Format::hm($minutes)`.
pub(crate) fn hm(minutes: i64) -> String {
    let time = minutes.unsigned_abs();
    let sign = if minutes < 0 { "-" } else { "" };
    format!("{sign}{:02}:{:02}", time / 60, time % 60)
}

/// `Format::hours($minutes)`.
pub(crate) fn hours(minutes: i64) -> String {
    format!("{} h", hm(minutes))
}

/// `Format::money($cents, $locale, $currency)`.
pub(crate) fn money(cents: i64, locale: &str, currency: &str) -> Result<String, Thrown> {
    let text = NumberFormatter::new(Some(locale), NumberFormatter::CURRENCY)
        .and_then(|formatter| formatter.format_currency(amount(cents), currency))
        .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))?;
    let text = text.unwrap_or_default();
    Ok(text.replace(['\u{00A0}', '\u{202F}'], " "))
}

/// The day as a key.
pub(crate) fn key(date: &DateTimeImmutable) -> String {
    date.format(DAY)
}

/// A number that `format()` gives.
pub(crate) fn number(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

/// Midnight of the day.
pub(crate) fn midnight(date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    start_of_day(date)
}

/// An `\InvalidArgumentException`.
pub(crate) fn invalid_argument(message: impl Into<String>) -> Thrown {
    Thrown::new("InvalidArgumentException", message.into(), 0)
}

/// A `\DomainException`.
pub(crate) fn domain_error(message: impl Into<String>) -> Thrown {
    Thrown::new("DomainException", message.into(), 0)
}

/// The error of a date or a number that has no text.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
pub(crate) fn refused(error: impl ToString) -> Thrown {
    Thrown::new("IntlException", error.to_string(), 0)
}
