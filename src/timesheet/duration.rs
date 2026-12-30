//! `src/Utils/Duration.php`: a duration in seconds, as text.

use php2rs_compatibility_tools::value::numeric::{is_numeric, round, string_to_float};

/// `Constraints\Duration`: the texts that a user can enter, without the
/// anchors.
pub const PATTERNS: [&str; 9] = [
    // Hours with decimals, which have a comma or a dot.
    "[0-9]{1,}",
    "[0-9]{1,}[,.]{1}[0-9]{1,}",
    // Hours, minutes and seconds with colons.
    "[0-9]{1,}:[0-9]{1,}:[0-9]{1,}",
    "[0-9]{1,}:[0-9]{1,}",
    // Time intervals as in ISO 8601.
    "[0-9]{1,}[hHmMsS]{1}",
    "[0-9]{1,}[hH]{1}[0-9]{1,}[mM]{1}",
    "[0-9]{1,}[hHmM]{1}[0-9]{1,}[sS]{1}",
    "[0-9]{1,}[mM]{1}[0-9]{1,}[sS]{1}",
    "[0-9]{1,}[hH]{1}[0-9]{1,}[mM]{1}[0-9]{1,}[sS]{1}",
];

/// The longest duration that a date can add.
const MAXIMUM: i64 = 315_360_000_000_000;

/// The regular expression for [`PATTERNS`].
pub fn regular_expression() -> String {
    format!("/^{}$/", PATTERNS.join("$|^"))
}

/// `(new Duration())->format($seconds)`: hours and minutes.
pub fn format(seconds: i64) -> String {
    let sign = if seconds <= -60 { "-" } else { "" };
    let minutes = seconds.abs() / 60;
    format!("{sign}{}:{:02}", minutes / 60, minutes % 60)
}

/// `(int) $digits`: a number that is too large becomes the largest one.
fn integer(digits: &str) -> i64 {
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return 0;
    }
    digits.parse().unwrap_or(i64::MAX)
}

/// Hours with decimals.
fn parse_decimal(text: &str) -> Option<i64> {
    let hours = string_to_float(text.replace(',', ".").as_bytes());
    // Without the rounding, "8.20" would be one second short.
    let seconds = round(hours * 3600.0, 0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the value is below the limit"
    )]
    let seconds = (seconds <= MAXIMUM as f64).then_some(seconds as i64);
    seconds
}

/// Hours, minutes and seconds with colons.
fn parse_colons(text: &str) -> Option<i64> {
    [3600, 60, 1]
        .into_iter()
        .zip(text.split(':'))
        .try_fold(0_i64, |sum, (unit, digits)| {
            sum.checked_add(integer(digits).checked_mul(unit)?)
        })
}

/// Numbers with a unit: `1h30m`.
fn parse_units(text: &str) -> Option<i64> {
    let mut sum = 0_i64;
    let mut digits = String::new();
    for letter in text.chars() {
        let unit = match letter.to_ascii_lowercase() {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => {
                digits.push(letter);
                continue;
            }
        };
        sum = sum.checked_add(integer(&digits).checked_mul(unit)?)?;
        digits.clear();
    }
    Some(sum)
}

/// `(new Duration())->parseDurationString($text)` for a text that one of the
/// [`PATTERNS`] matches. `None` when the duration is too long.
pub fn parse(text: &str) -> Option<i64> {
    let seconds = if text.contains(':') {
        parse_colons(text)
    } else if text.contains(['.', ',']) || is_numeric(text.as_bytes()) {
        parse_decimal(text)
    } else {
        parse_units(text)
    };
    seconds.filter(|seconds| *seconds <= MAXIMUM)
}
