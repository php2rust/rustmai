//! The formats of dates: `src/Utils/FormFormatConverter.php`,
//! `src/Utils/JavascriptFormatConverter.php` and the dates of
//! `src/Utils/LocaleFormatter.php`.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::intl_format::{IntlDateFormatter, Number, NumberFormatter};
use php2rs_compatibility_tools::regex::preg_quote;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::string::trim;
use symfony_intl::currencies::Currencies;

use crate::locales;

/// A text of a format and what replaces it.
type Rule = (&'static str, &'static str);

/// The formats of the forms. Each year has four digits, because the date
/// picker of the browser reads "22" as 1922.
const FORM_RULES: [Rule; 8] = [
    ("'h'", "\\h"),
    ("yy", "yyyy"),
    ("y", "yyyy"),
    ("mm", "i"),
    ("a", "A"),
    ("HH", "H"),
    ("h", "g"),
    ("H", "G"),
];

/// The formats of Luxon, the date library of the browser. The rule for
/// `EEEEEE` is before that for `EE`, as `strtr()` takes the longest text.
const JAVASCRIPT_RULES: [Rule; 11] = [
    ("EEEEEE", "dd"),
    ("ZZZZZ", "Z"),
    ("yyyy", "YYYY"),
    ("ZZZ", "ZZ"),
    ("'T'", "T"),
    ("yy", "YYYY"),
    ("dd", "DD"),
    ("EE", "ddd"),
    ("y", "YYYY"),
    ("d", "D"),
    ("a", "A"),
];

const DAY_SINGLE: &str = "(([1-9])|([1-2][0-9])|(3[01]))";
const DAY_DOUBLE: &str = "((0[1-9])|([1-2][0-9])|(3[01]))";
const MONTH_SINGLE: &str = "(([1-9])|([1][0-2]))";
const MONTH_DOUBLE: &str = "((0[1-9])|([1][0-2]))";
const YEAR: &str = r"(19|20)\d{2}";
const HOUR_SINGLE: &str = "([0-9]|[1][0-9]|2[0-3])";
const HOUR_DOUBLE: &str = "([0-9]|[01][0-9]|2[0-3])";
const MINUTES: &str = "([0-5][0-9])";
const HALF_DAY: &str = "(AM|PM|am|pm){1}";
/// The letter "h" of the French format "HH 'h' mm" while the other letters
/// are replaced.
const LETTER_H: &str = "*****";

/// The expressions for the letters of a format. Each rule works on the result
/// of the one before it.
const PATTERN_RULES: [Rule; 21] = [
    ("B", ""),
    ("\\\\h", LETTER_H),
    ("\\h", LETTER_H),
    ("'h'", LETTER_H),
    ("dd", DAY_DOUBLE),
    ("d", DAY_SINGLE),
    ("MM", MONTH_DOUBLE),
    ("M", MONTH_SINGLE),
    ("yyyy", YEAR),
    ("yy", YEAR),
    ("y", YEAR),
    ("HH", HOUR_DOUBLE),
    ("H", HOUR_DOUBLE),
    ("G", HOUR_SINGLE),
    ("h", HOUR_SINGLE),
    ("g", HOUR_SINGLE),
    ("i", MINUTES),
    ("mm", MINUTES),
    ("A", HALF_DAY),
    ("a", HALF_DAY),
    (LETTER_H, "h"),
];

/// `strtr($text, $rules)`, for rules with the longest text first.
fn replace_each(text: &str, rules: &[Rule]) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some((from, to)) = rules.iter().find(|(from, _)| rest.starts_with(from)) {
            result.push_str(to);
            rest = &rest[from.len()..];
        } else {
            result.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    result
}

/// `FormFormatConverter::convert($format)`.
pub fn for_form(format: &str) -> String {
    replace_each(format, &FORM_RULES)
}

/// `JavascriptFormatConverter::convert($format)`.
pub fn for_javascript(format: &str) -> String {
    replace_each(format, &JAVASCRIPT_RULES)
}

/// `FormFormatConverter::convertToPattern($format)`: the attribute `pattern`
/// of an input element.
pub fn html_pattern(format: &str) -> String {
    PATTERN_RULES
        .iter()
        .fold(format.to_owned(), |pattern, (from, to)| {
            pattern.replace(from, to)
        })
}

/// `FormFormatConverter::convertToPattern($format, false)`: a regular
/// expression.
pub fn regular_expression(format: &str) -> String {
    let quoted = preg_quote(format.as_bytes(), Some(b'/'));
    format!("/^{}$/", html_pattern(&String::from_utf8_lossy(&quoted)))
}

/// `new IntlDateFormatter(…)` with an own pattern.
///
/// # Errors
///
/// The time zone or the pattern is not valid.
pub fn date_formatter(
    locale: &str,
    timezone: &str,
    pattern: &str,
) -> Result<IntlDateFormatter, Thrown> {
    IntlDateFormatter::new(
        Some(locale),
        IntlDateFormatter::MEDIUM,
        IntlDateFormatter::MEDIUM,
        Some(timezone),
        Some(IntlDateFormatter::GREGORIAN),
        Some(pattern),
    )
    .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
}

/// A date in the time zone of the date.
fn format(locale: &str, date: &DateTimeImmutable, pattern: &str) -> Result<String, Thrown> {
    let formatter = date_formatter(locale, &date.get_timezone().get_name(), pattern)?;
    formatter
        .format_datetime(date)
        .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
}

/// `monthName($date, true)`: a month with its year.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn month_and_year(locale: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    format(locale, date, "LLLL yyyy")
}

/// `quarterName($date, true)`: a quarter with its year.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn quarter_and_year(locale: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    format(locale, date, "QQQ yyyy")
}

/// `dayName($date, true)`: the short name of the day.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn short_day(locale: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    format(locale, date, "EE")
}

/// `dayName($date)`.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn day(locale: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    format(locale, date, "EEEE")
}

/// `monthName($date)`.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn month(locale: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    format(locale, date, "LLLL")
}

/// `dateShort($date)`, in a time zone.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn date_short(
    locale: &str,
    timezone: &str,
    date: &DateTimeImmutable,
) -> Result<String, Thrown> {
    let zoned = date_formatter(locale, timezone, locales::date_format(locale))?;
    zoned
        .format_datetime(date)
        .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
}

/// `time($date)`: the time of a date in a locale.
///
/// # Errors
///
/// The formatter does not take the date.
pub fn time(locale: &str, timezone: &str, date: &DateTimeImmutable) -> Result<String, Thrown> {
    let zoned = date_formatter(locale, timezone, locales::time_format(locale))?;
    zoned
        .format_datetime(date)
        .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
}

/// A number with two decimals.
///
/// # Errors
///
/// The locale is not known.
pub fn decimal(locale: &str, number: f64) -> Result<Option<String>, Thrown> {
    let error = |error: php2rs_compatibility_tools::intl_format::Error| {
        Thrown::new("IntlException", error.to_string(), 0)
    };
    let mut formatter =
        NumberFormatter::new(Some(locale), NumberFormatter::DECIMAL).map_err(error)?;
    formatter
        .set_attribute(NumberFormatter::FRACTION_DIGITS, Number::Int(2))
        .map_err(error)?;
    formatter
        .format(Number::Float(number), NumberFormatter::TYPE_DEFAULT)
        .map_err(error)
}

/// `durationDecimal($seconds)`: the hours with two decimals.
///
/// # Errors
///
/// The locale is not known.
pub fn duration_decimal(locale: &str, seconds: i64) -> Result<String, Thrown> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "PHP divides two integers in the same way"
    )]
    let hours = round(seconds as f64 / 3600.0, 2);
    Ok(decimal(locale, hours)?.unwrap_or_default())
}

/// `amount($amount)`: a number with the digits that it needs.
///
/// # Errors
///
/// The locale is not known.
pub fn amount(locale: &str, number: f64) -> Result<String, Thrown> {
    let formatted = NumberFormatter::new(Some(locale), NumberFormatter::DECIMAL)
        .and_then(|formatter| {
            formatter.format(Number::Float(number), NumberFormatter::TYPE_DEFAULT)
        })
        .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))?;
    Ok(formatted.unwrap_or_default())
}

/// `currency($currency)`: the symbol of a currency, or else its code.
pub fn currency_symbol(locale: &str, currency: &str) -> String {
    let symbol = Currencies::get_symbol(&currency.to_uppercase(), Some(locale));
    symbol.unwrap_or_else(|_| currency.to_owned())
}

/// `money($amount, $currency, $withCurrency)`: an amount in a locale. It is
/// `None` for a currency that is not valid.
///
/// # Errors
///
/// The currency has no known number of digits.
pub fn money(
    locale: &str,
    amount: f64,
    currency: Option<&str>,
    with_symbol: bool,
) -> Result<Option<String>, Thrown> {
    let error = |error: php2rs_compatibility_tools::intl_format::Error| {
        Thrown::new("IntlException", error.to_string(), 0)
    };
    let mut formatter =
        NumberFormatter::new(Some(locale), NumberFormatter::CURRENCY).map_err(error)?;
    let half_up = Number::Int(i64::from(NumberFormatter::ROUND_HALFUP));
    formatter
        .set_attribute(NumberFormatter::ROUNDING_MODE, half_up)
        .map_err(error)?;
    if let Some(currency) = currency.filter(|_| with_symbol) {
        return formatter.format_currency(amount, currency).map_err(error);
    }

    for (attribute, text) in [
        (NumberFormatter::POSITIVE_PREFIX, ""),
        (NumberFormatter::POSITIVE_SUFFIX, ""),
        (NumberFormatter::NEGATIVE_PREFIX, "-"),
        (NumberFormatter::NEGATIVE_SUFFIX, ""),
    ] {
        formatter.set_text_attribute(attribute, text);
    }
    // Without a currency, the locale gives the number of digits.
    if let Some(currency) = currency {
        let digits = Currencies::get_fraction_digits(&currency.to_uppercase())
            .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        formatter
            .set_attribute(NumberFormatter::FRACTION_DIGITS, Number::Int(digits))
            .map_err(error)?;
    }
    formatter
        .format(Number::Float(amount), NumberFormatter::TYPE_DEFAULT)
        .map_err(error)
}

/// The length after which `comment1line` cuts a text that must be short, and
/// the length of what stays, in bytes.
const SHORT_LINE: (usize, usize) = (52, 50);

/// The same two lengths for `comment2html`.
const SHORT_COMMENT: (usize, usize) = (101, 100);

/// `commentOneLiner($content, $fullLength)` of
/// `src/Twig/Runtime/MarkdownExtension.php`: the first line of a text that is
/// already HTML, with a mark when there is more text.
pub fn first_line(content: &[u8], is_full: bool) -> Vec<u8> {
    if content.is_empty() || content == b"0" {
        return Vec::new();
    }
    let (limit, length) = SHORT_LINE;
    let is_cut = !is_full && content.len() > limit;
    let content = if is_cut {
        trim(&content[..length])
    } else {
        content
    };
    let end = content.iter().position(|&byte| byte == b'\n');
    let mut line = content[..end.unwrap_or(content.len())].to_vec();
    if end.is_some() || is_cut {
        line.extend_from_slice(b" &hellip;");
    }
    line
}

/// `nl2br(htmlspecialchars($text))`: the text as HTML, with an element before
/// each line end.
pub fn line_breaks(text: &[u8]) -> String {
    let text = htmlspecialchars(text);
    let text = String::from_utf8_lossy(&text);
    let mut result = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if matches!(character, '\r' | '\n') {
            result.push_str("<br />");
            result.push(character);
            let is_pair = |next: &char| matches!(next, '\r' | '\n') && *next != character;
            result.extend(characters.next_if(is_pair));
        } else {
            result.push(character);
        }
    }
    result
}

/// `commentContent($content, $fullLength)` of
/// `src/Twig/Runtime/MarkdownExtension.php`, without Markdown: a comment in
/// full as HTML, or the begin of a text that is already HTML.
pub fn comment(content: &[u8], is_full: bool) -> Vec<u8> {
    let content = shortened(content, is_full);
    if is_full && !content.is_empty() {
        return format!("<p>{}</p>", line_breaks(&content)).into_bytes();
    }
    content
}

/// The begin of a long comment with a mark, or the comment in full.
pub fn shortened(content: &[u8], is_full: bool) -> Vec<u8> {
    // PHP takes "0" as empty.
    if matches!(content, b"" | b"0") {
        return Vec::new();
    }
    let (limit, length) = SHORT_COMMENT;
    if is_full || content.len() <= limit {
        return content.to_vec();
    }
    let mut short = trim(&content[..length]).to_vec();
    short.extend_from_slice(b" &hellip;");
    short
}
