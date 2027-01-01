//! The dates and the money of `src/Twig/LocaleFormatExtensions.php`, as the
//! compiled templates call them.

#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the signature that a Twig callable has"
)]

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value};
use twig::Error;
use twig::runtime::{Call, R};

use super::functions::{text, with_extension};
use crate::export::format::two_decimals;
use crate::form::date_range;
use crate::timesheet::seconds_of;
use crate::user::User;
use crate::{format, locales, markdown};

/// A date argument. A text is a date in the time zone of the user; no text
/// and a text that is not valid give no date.
fn date(arguments: &[Value]) -> Option<DateTimeImmutable> {
    match arguments.first()? {
        Value::String(text) if !text.is_empty() => {
            DateTimeImmutable::new(&text.to_string_lossy(), None).ok()
        }
        value => date_of(value),
    }
}

/// A date argument that must be there.
fn required_date(arguments: &[Value]) -> Result<DateTimeImmutable, Error> {
    let date = arguments.first().and_then(date_of);
    date.ok_or_else(|| Error::logic("The filter needs a date."))
}

/// A date with a pattern that depends on the locale of the user.
fn formatted(call: &Call<'_>, arguments: &[Value], pattern: impl Fn(&str) -> String) -> R {
    let Some(date) = date(arguments) else {
        return Ok(Value::from(""));
    };
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let zone = date_default_timezone_get().get_name();
        let formatter = format::date_formatter(locale, &zone, &pattern(locale))?;
        let text = formatter.format_datetime(&date);
        let text = text.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))?;
        Ok(Value::from(text))
    })
}

/// `$date|date_short`.
pub fn date_short(call: &Call<'_>, arguments: Vec<Value>) -> R {
    formatted(call, &arguments, |locale| {
        locales::date_format(locale).to_owned()
    })
}

/// `$date|time`.
pub fn time(call: &Call<'_>, arguments: Vec<Value>) -> R {
    formatted(call, &arguments, |locale| {
        locales::time_format(locale).to_owned()
    })
}

/// The format of a date with its time.
fn date_time_format(locale: &str) -> String {
    let (date, time) = (locales::date_format(locale), locales::time_format(locale));
    format!("{date} {time}")
}

/// `$date|date_time`.
pub fn date_time(call: &Call<'_>, arguments: Vec<Value>) -> R {
    formatted(call, &arguments, date_time_format)
}

/// `month_names($year)`: the names of the 12 months, with the year if there
/// is one.
pub fn month_names(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let year = arguments.first().is_some_and(|year| !year.is_null());
    let year = year.then(|| text(&arguments, 0));
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let mut names = Vec::new();
        for month in 1..=12 {
            let day = format!("{}-{month:02}-10", year.as_deref().unwrap_or("2000"));
            let day = DateTimeImmutable::new(&day, None);
            let day = day.map_err(|error| thrown(&error))?;
            names.push(Value::from(match &year {
                Some(_) => format::month_and_year(locale, &day)?,
                None => format::month(locale, &day)?,
            }));
        }
        Ok(PhpArray::list(names).into())
    })
}

/// `$date|month_name($withYear)`.
pub fn month_name(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let date = required_date(&arguments)?;
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let name = if arguments.get(1).is_some_and(Value::is_truthy) {
            format::month_and_year(locale, &date)?
        } else {
            format::month(locale, &date)?
        };
        Ok(Value::from(name))
    })
}

/// `$date|day_name($short)`.
pub fn day_name(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let date = required_date(&arguments)?;
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let name = if arguments.get(1).is_some_and(Value::is_truthy) {
            format::short_day(locale, &date)?
        } else {
            format::day(locale, &date)?
        };
        Ok(Value::from(name))
    })
}

/// `$date|date_weekday($spacer)`: the name and the number of the day.
pub fn date_weekday(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let date = required_date(&arguments)?;
    let spacer = match arguments.get(1) {
        Some(_) => text(&arguments, 1),
        None => " ".to_owned(),
    };
    with_extension(call, |extension| {
        let name = format::short_day(extension.format_locale(), &date)?;
        Ok(Value::from(format!("{name}{spacer}{}", date.format("d"))))
    })
}

/// `$date|report_date`.
pub fn report_date(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(required_date(&arguments)?.format("Y-m-d")))
}

/// `report_date($year, $month, $day)`: a day in the default time zone, with
/// the time now.
pub fn build_report_date(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let mut parts = [0; 3];
    for (part, (name, range)) in [("year", 1980..=2100), ("month", 1..=12), ("day", 1..=31)]
        .into_iter()
        .enumerate()
    {
        let number = arguments.get(part).map_or(1, to_int);
        if !range.contains(&number) {
            let message = format!("Unknown {name}: {number}");
            return Err(Thrown::new("InvalidArgumentException", message, 0).into());
        }
        parts[part] = number;
    }
    let [year, month, day] = parts;
    let date = DateTimeImmutable::now().set_date(year, month, day);
    let date = date.map_err(|error| thrown(&error))?;
    Ok(DateTime::object(date))
}

/// `$date is weekend`.
pub fn is_weekend(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let date = arguments.first().and_then(date_of);
    let is_weekend = date.is_some_and(|date| ["6", "7"].contains(&date.format("N").as_str()));
    Ok(Value::Bool(is_weekend))
}

/// `$date is today`, in the time zone of the date.
pub fn is_today(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let is_today = arguments.first().and_then(date_of).is_some_and(|date| {
        let now = DateTimeImmutable::now().set_timezone(&date.get_timezone());
        now.format("Y-m-d") == date.format("Y-m-d")
    });
    Ok(Value::Bool(is_today))
}

/// `locale_format($name)`: a pattern of ICU.
pub fn locale_format(call: &Call<'_>, arguments: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let format = match text(&arguments, 0).as_str() {
            "date" => locales::date_format(locale).to_owned(),
            "time" => locales::time_format(locale).to_owned(),
            "datetime" | "date-time" => date_time_format(locale),
            name => {
                let message = format!("Unknown format name: {name}");
                return Err(Error::exception("InvalidArgumentException", message));
            }
        };
        Ok(Value::from(format))
    })
}

/// `$format|js_format`.
pub fn js_format(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(format::for_javascript(&text(&arguments, 0))))
}

/// `$format|pattern`.
pub fn pattern(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(format::html_pattern(&text(&arguments, 0))))
}

/// `create_date($date, $user)`.
pub fn create_date(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let user = arguments.get(1).and_then(Value::as_object);
    let zone = match user.and_then(|user| user.downcast_ref::<User>()) {
        Some(user) => DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?,
        None => date_default_timezone_get(),
    };
    let date = DateTimeImmutable::new(&text(&arguments, 0), Some(&zone));
    Ok(DateTime::object(date.map_err(|error| thrown(&error))?))
}

/// `date_range($begin, $end)`: the range as a link has it.
pub fn date_range(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let begin = required_date(&arguments)?;
    let end = required_date(arguments.get(1..).unwrap_or_default())?;
    Ok(Value::from(date_range::link_text(&begin, &end)))
}

/// `form_time_presets($timezone)`: the times of a day that a field offers.
pub fn form_time_presets(call: &Call<'_>, arguments: Vec<Value>) -> R {
    /// The minutes of a day.
    const DAY: i64 = 24 * 60;

    let step = with_extension(call, |extension| {
        Ok(extension.configuration.time_increment_minutes())
    })?;
    if step < 5 {
        return Ok(Value::Array(PhpArray::new()));
    }
    let zone = DateTimeZone::new(&text(&arguments, 0)).map_err(|error| thrown(&error))?;
    let step_size = usize::try_from(step).unwrap_or(usize::MAX);
    let mut date = DateTimeImmutable::new("today", Some(&zone)).map_err(|error| thrown(&error))?;
    let mut presets = vec![Value::new_object(date.clone())];
    for _ in (step..=DAY - step).step_by(step_size) {
        let next = date.modify(&format!("+{step} minutes"));
        date = next.map_err(|error| thrown(&error))?;
        presets.push(Value::new_object(date.clone()));
    }
    Ok(Value::Array(PhpArray::list(presets)))
}

/// `$amount|money($currency, $withCurrency)`.
pub fn money(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let amount = arguments.first().map_or(0.0, to_float);
    let currency = arguments.get(1).filter(|currency| !currency.is_null());
    let currency = currency.map(|_| text(&arguments, 1));
    let with_symbol = arguments.get(2).is_none_or(Value::is_truthy);
    with_extension(call, |extension| {
        let locale = extension.format_locale();
        let text = format::money(locale, amount, currency.as_deref(), with_symbol)?;
        Ok(Value::from(text.unwrap_or_default()))
    })
}

/// `$amount|amount`: a number of the user's language.
pub fn amount(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let amount = arguments.first().filter(|amount| !amount.is_null());
    let Some(amount) = amount.filter(|_| !text(&arguments, 0).is_empty()) else {
        return Ok(Value::from("0"));
    };
    with_extension(call, |extension| {
        let text = format::amount(extension.format_locale(), to_float(amount))?;
        Ok(Value::from(text))
    })
}

/// `$duration|duration_decimal`: the hours with two decimals.
pub fn duration_decimal(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let seconds = seconds_of(arguments.first().unwrap_or(&Value::Null))?;
    with_extension(call, |extension| {
        let text = format::duration_decimal(extension.format_locale(), seconds)?;
        Ok(Value::from(text))
    })
}

/// `multilineIndent($string, $indent)`: `$indent` before each line.
pub fn indented(string: &str, indent: &str) -> String {
    if string.is_empty() {
        return String::new();
    }
    let string = string.replace("\r\n", "\n");
    let lines = string.split('\n').map(|line| format!("{indent}{line}"));
    lines.collect::<Vec<_>>().join("\n")
}

/// `$string|multiline_indent($indent)`.
pub fn multiline_indent(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let (string, indent) = (text(&arguments, 0), text(&arguments, 1));
    Ok(Value::from(indented(&string, &indent)))
}

/// `isMarkdownEnabled()`: the descriptions and the comments are Markdown.
fn is_markdown(call: &Call<'_>) -> Result<bool, Error> {
    with_extension(call, |extension| {
        let setting = extension.configuration.find("timesheet.markdown_content");
        Ok(setting.is_truthy())
    })
}

/// `$content|desc2html`: the description of a record as HTML.
pub fn desc2html(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let content = text(&arguments, 0);
    // PHP takes "0" as empty.
    if matches!(content.as_str(), "" | "0") {
        return Ok(Value::from(""));
    }
    Ok(Value::from(if is_markdown(call)? {
        markdown::without_headings(&content)
    } else {
        format::line_breaks(content.as_bytes())
    }))
}

/// `$content|md2html`: Markdown as HTML.
pub fn md2html(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(markdown::full(&text(&arguments, 0))))
}

/// `$input|nl2str($newline)`: another text in place of each line end.
pub fn nl2str(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let input = text(&arguments, 0).replace("\r\n", "\n");
    let newline = text(&arguments, 1);
    Ok(Value::from(input.replace(['\r', '\n'], &newline)))
}

/// `$content|comment1line($fullLength)`: the first line of a text that is
/// already HTML.
pub fn comment1line(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let content = arguments.first().and_then(Value::to_php_string);
    let content = content.unwrap_or_default();
    let is_full = arguments.get(1).is_none_or(Value::is_truthy);
    Ok(Value::String(PhpString::from(format::first_line(
        content.as_bytes(),
        is_full,
    ))))
}

/// `$content|comment2html($fullLength)`: a comment as HTML.
pub fn comment2html(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let content = arguments.first().and_then(Value::to_php_string);
    let content = content.unwrap_or_default();
    let is_full = arguments.get(1).is_none_or(Value::is_truthy);
    let html = if is_markdown(call)? {
        let content = format::shortened(content.as_bytes(), is_full);
        markdown::without_headings(&String::from_utf8_lossy(&content)).into_bytes()
    } else {
        format::comment(content.as_bytes(), is_full)
    };
    Ok(Value::String(PhpString::from(html)))
}

/// `$duration|chart_duration`: the hours with two decimals.
pub fn chart_duration(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let seconds = arguments.first().map_or(0.0, to_float);
    let hours = round(seconds / 3600.0, 2);
    Ok(Value::from(format!("{hours:.2}")))
}

/// `$money|chart_money`: a number with two decimals.
pub fn chart_money(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let money = arguments.first().map_or(0.0, to_float);
    Ok(Value::from(format!("{:.2}", two_decimals(money))))
}
