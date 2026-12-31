//! `Model/Hours.php`, `Service/Weekdays.php` and `Service/Csv.php`: the texts
//! of the reports.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::format::date_formatter;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::intl_format::{Error, Number, NumberFormatter};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation::php::csv::fputcsv;
use symfony_translation_contracts::TranslatorInterface as _;
use twig::runtime::string::mb_title_case;

const HOUR: i64 = 3600;
const MINUTE: i64 = 60;
/// A number that does not exist.
pub(crate) const NOTHING: &str = "—";

fn intl(error: &Error) -> Thrown {
    Thrown::new("IntlException", error.to_string(), 0)
}

/// `Hours::format($seconds)`.
pub(crate) fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let seconds = seconds.abs();
    let minutes = seconds % HOUR / MINUTE;
    format!("{sign}{}:{minutes:02}", seconds / HOUR)
}

/// `Hours::decimal($seconds)`.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(crate) fn hours(seconds: i64) -> f64 {
    round(seconds as f64 / HOUR as f64, 2)
}

/// `Hours::number($value, $decimals)`.
pub(crate) fn number(locale: &str, value: Number, decimals: i64) -> Result<String, Thrown> {
    let mut formatter = NumberFormatter::new(Some(locale), NumberFormatter::DECIMAL)
        .map_err(|error| intl(&error))?;
    formatter
        .set_attribute(NumberFormatter::FRACTION_DIGITS, Number::Int(decimals))
        .map_err(|error| intl(&error))?;
    let text = formatter
        .format(value, NumberFormatter::TYPE_DEFAULT)
        .map_err(|error| intl(&error))?;
    Ok(text.unwrap_or_default())
}

/// `Hours::formatPercent(Hours::percent($part, $total))`.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as floats"
)]
pub(crate) fn percent(locale: &str, part: i64, total: i64) -> Result<String, Thrown> {
    if total == 0 {
        return Ok(NOTHING.to_owned());
    }
    let share = round(part as f64 / total as f64 * 100.0, 1);
    Ok(format!("{} %", number(locale, Number::Float(share), 1)?))
}

/// `Weekdays::names($locale, $pattern)`: from Monday to Sunday.
pub(crate) fn weekdays(locale: &str, pattern: &str) -> Result<Vec<String>, Thrown> {
    let formatter = date_formatter(locale, "UTC", pattern)?;
    // 2024-01-01 was a Monday.
    let days = (1..=7).map(|day| {
        let day = utc_date(&format!("2024-01-{day:02}"))?;
        let name = formatter.format_datetime(&day);
        let name = mb_title_case(name.map_err(|error| intl(&error))?.as_bytes(), b"UTF-8");
        Ok(String::from_utf8_lossy(&name).into_owned())
    });
    days.collect()
}

/// `trans($key)` for each key.
pub(crate) fn translated<const N: usize>(
    locale: String,
    keys: [&str; N],
) -> Result<[String; N], Throwable> {
    let translator = RequestTranslator::new(locale);
    let mut texts = keys.map(str::to_owned);
    for text in &mut texts {
        let found = translator.trans(Some(text.as_bytes()), &PhpArray::new(), None, None);
        *text = String::from_utf8_lossy(found.map_err(throwable)?.as_bytes()).into_owned();
    }
    Ok(texts)
}

/// A number of hours in a file.
pub(crate) fn cell(hours: f64) -> String {
    text(&hours.into()).unwrap_or_default()
}

/// `Csv::response($filename, $header, $rows)`.
pub(crate) fn csv(
    name: &str,
    titles: Vec<String>,
    rows: impl IntoIterator<Item = Vec<String>>,
) -> Result<Response, Throwable> {
    let mut file = Vec::new();
    for row in std::iter::once(titles).chain(rows) {
        let cells: Vec<_> = row.into_iter().map(String::into_bytes).collect();
        file.extend(fputcsv(&cells, b',', b'"', b"\n"));
    }
    let name = format!("attachment; filename=\"{name}\"");
    let headers = [
        ("Content-Type", "text/csv; charset=utf-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}
