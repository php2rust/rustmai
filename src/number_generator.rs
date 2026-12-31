//! `src/Utils/NumberGenerator.php`: makes a number from a format such as
//! `{Y}-{cc,4}`, and `calculateNext...Number()` of the services.

use std::sync::atomic::{AtomicI64, Ordering};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpString, Thrown, Value};

use crate::doctrine::entity::text;

/// How many numbers that exist a service skips for a new entity.
const SKIPPED_NUMBERS: i64 = 100;

fn invalid(message: &str) -> Thrown {
    Thrown::new("InvalidArgumentException", message, 0)
}

/// The number after a `+`, a `-` or a `,`.
fn number(text: &str, message: &str) -> Result<i64, Thrown> {
    if !is_numeric(&PhpString::from(text)) {
        return Err(invalid(message));
    }
    Ok(to_int(&Value::from(text)))
}

/// A part of the format without its braces, such as `cc+10,4`.
#[derive(Debug, PartialEq, Eq)]
struct Part<'a> {
    format: &'a str,
    /// The number to add, at least 1 when the part has none.
    increase: i64,
    /// The least number of characters.
    length: Option<usize>,
}

/// The operators of a part.
const OPERATORS: [char; 3] = ['+', '-', ','];

impl<'a> Part<'a> {
    /// Reads a part. `start` is added to the number to add.
    fn parse(pattern: &'a str, start: i64) -> Result<Self, Thrown> {
        let end = pattern.find(OPERATORS).unwrap_or(pattern.len());
        let (format, mut rest) = pattern.split_at(end);
        let (mut increase, mut length) = (start, None);
        while !rest.is_empty() {
            let value = rest.trim_start_matches(OPERATORS);
            // Of some operators one after the other, only the last one counts.
            let operators = &rest[..rest.len() - value.len()];
            let end = value.find(OPERATORS).unwrap_or(value.len());
            let (value, next) = value.split_at(end);
            match operators.chars().last() {
                Some('+') => {
                    let value = number(value, "Unknown increment found")?;
                    increase = increase.saturating_add(value);
                }
                Some('-') => {
                    let value = number(value, "Unknown decrement found")?;
                    increase = increase.saturating_sub(value);
                }
                _ => {
                    let message = "Unknown format length found";
                    let characters = number(value, message)?;
                    if characters.to_string() != value {
                        return Err(invalid(message));
                    }
                    length = usize::try_from(characters).ok();
                }
            }
            rest = next;
        }
        Ok(Self {
            format,
            increase: if increase == 0 { 1 } else { increase },
            length,
        })
    }
}

/// `getNumber()`: the format with a text for each part in braces. `replace`
/// gets the name of the part and the number to add; without a result, the
/// part stays as it is. `start` is added to each number to add.
///
/// # Errors
///
/// The format is not valid.
pub fn generate(
    format: &str,
    start: i64,
    replace: impl Fn(&str, i64) -> Result<Option<String>, Thrown>,
) -> Result<String, Thrown> {
    let mut result = format.to_owned();
    let mut rest = format;
    while let Some(begin) = rest.find('{') {
        let Some(length) = rest[begin..].find('}') else {
            break;
        };
        let original = &rest[begin..=begin + length];
        rest = &rest[begin + length + 1..];
        let pattern = original.replace(['{', '}'], "");
        let part = Part::parse(&pattern, start)?;
        let text = replace(part.format, part.increase)?.unwrap_or_else(|| original.to_owned());
        let zeros = part.length.unwrap_or(0).saturating_sub(text.len());
        result = result.replace(original, &format!("{}{text}", "0".repeat(zeros)));
    }
    Ok(result)
}

/// The number for an entity that is the `count`th one. `counter` is the name
/// of the part with the count.
fn number_of(
    format: &str,
    counter: &str,
    date: &DateTimeImmutable,
    count: i64,
) -> Result<String, Thrown> {
    let part = |format: &str| date.format(format);
    let sum = |format: &str, increase: i64| {
        let number: i64 = part(format).parse().unwrap_or_default();
        number.saturating_add(increase).to_string()
    };
    generate(format, 0, |name, increase| {
        Ok(Some(match name {
            "Y" => part("Y"),
            "y" => part("y"),
            "M" => part("m"),
            "m" => part("n"),
            "D" => part("d"),
            "d" => part("j"),
            "YY" => sum("Y", increase),
            "yy" => sum("y", increase),
            "MM" => sum("m", increase),
            "DD" => sum("d", increase),
            _ if name == counter => count.saturating_add(increase).to_string(),
            _ => return Ok(None),
        }))
    })
}

/// A number that no entity has, or `None` without a format. `count` gives
/// how many entities there are, and `exists` tells if one has a number.
/// `generated` is how far a service went with its last number: it does not
/// give a number two times, also if nothing was stored.
///
/// # Errors
///
/// The format is not valid, or what the two functions report.
pub fn next(
    format: &Value,
    counter: &str,
    date: &DateTimeImmutable,
    generated: &AtomicI64,
    count: impl Fn() -> Result<i64, Thrown>,
    exists: impl Fn(&str) -> Result<bool, Thrown>,
) -> Result<Option<String>, Thrown> {
    let Some(format) = text(format).filter(|format| !format.is_empty() && format != "0") else {
        return Ok(None);
    };
    // The numbers are texts, so the database cannot give the highest one.
    let count = count()?;
    let first = generated.load(Ordering::Relaxed) + 1;
    for distance in first..=first + SKIPPED_NUMBERS {
        let number = number_of(&format, counter, date, count + distance)?;
        if !exists(&number)? {
            generated.store(distance, Ordering::Relaxed);
            return Ok(Some(number));
        }
    }
    Ok(None)
}
