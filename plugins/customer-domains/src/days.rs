//! `Domain/Days.php` and `Twig/DaysExtension.php`: how long it takes until a
//! date.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
use twig::Error;
use twig::runtime::Call;

pub(crate) const DAY: i64 = 86_400;
const MOST: i64 = 400;

/// `time()`.
pub(crate) fn now() -> i64 {
    DateTimeImmutable::now().get_timestamp()
}

/// `read($text)`: "30, 14, 7" as numbers.
pub(crate) fn read(text: &str) -> Vec<i64> {
    let mut days = Vec::new();
    let numbers = text.split(|c: char| !c.is_ascii_digit());
    for day in numbers.filter_map(|number| number.parse().ok()) {
        if (1..=MOST).contains(&day) && !days.contains(&day) {
            days.push(day);
        }
    }
    days
}

/// `left($expires)`: whole days, less than zero once it is over.
pub(crate) fn left(expires: i64) -> i64 {
    expires.saturating_sub(now()).div_euclid(DAY)
}

/// `stage($expires, $days)`: the smallest of the days that a date has reached.
/// It is 0 once it is over, and nothing while it is still far.
pub(crate) fn stage(expires: i64, days: &[i64]) -> Option<i64> {
    let left = left(expires);
    if left < 0 {
        return Some(0);
    }
    days.iter().copied().filter(|day| left <= *day).min()
}

/// `customer_domains_days_left($expires)` in a template.
#[expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "Twig calls each function like this"
)]
pub(crate) fn days_left(_: &Call<'_>, arguments: Vec<Value>) -> Result<Value, Error> {
    Ok(left(arguments.first().map(to_int).unwrap_or_default()).into())
}
