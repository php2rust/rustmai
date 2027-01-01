//! Durations and parts of them, as both reports write them.

use php2rs_compatibility_tools::value::numeric::round;

pub(crate) const HOUR: i64 = 3600;
const MINUTE: i64 = 60;

/// `hm($seconds)`: hours and complete minutes.
pub(crate) fn hm(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / HOUR, seconds % HOUR / MINUTE)
}

/// A part of a whole, or 0 if there is no whole.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP divides two numbers as floating point numbers too"
)]
pub(crate) fn ratio(part: i64, whole: i64) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    part as f64 / whole as f64
}

/// The part in percent, with two digits after the point.
pub(crate) fn percent(part: i64, whole: i64) -> f64 {
    round(ratio(part, whole) * 100.0, 2)
}

/// The seconds in hours, with two digits after the point.
pub(crate) fn hours(seconds: i64) -> f64 {
    round(ratio(seconds, HOUR), 2)
}
