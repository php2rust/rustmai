//! `Model/Hours.php`: the hours of a plan as texts.

use php2rs_compatibility_tools::value::{Value, numeric};

const HOUR: f64 = 3600.0;
/// A number that does not exist.
pub(crate) const NOTHING: &str = "—";
/// A total below this one is zero.
const LEAST_TOTAL: f64 = 0.00001;

/// `round($hours)`.
pub(crate) fn round(hours: f64) -> f64 {
    numeric::round(hours, 2)
}

/// `fromSeconds($seconds)`.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(crate) fn from_seconds(seconds: i64) -> f64 {
    round(seconds as f64 / HOUR)
}

/// `plain($hours)`: with two places.
pub(crate) fn plain(hours: f64) -> String {
    // The sum removes the sign of a zero.
    format!("{:.2}", round(hours) + 0.0)
}

/// `format($hours)`.
pub(crate) fn format(hours: f64) -> String {
    format!("{} h", plain(hours))
}

/// `percent($value)`.
pub(crate) fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| NOTHING.to_owned(), |value| format!("{}%", plain(value)))
}

/// `safePercent($part, $total)`.
pub(crate) fn share(part: f64, total: f64) -> Option<f64> {
    (total.abs() >= LEAST_TOTAL).then(|| round(part / total * 100.0))
}

/// The sum as PHP makes it: that of no number is 0.0 and not -0.0.
pub(crate) fn sum(hours: impl Iterator<Item = f64>) -> f64 {
    hours.fold(0.0, |sum, hours| sum + hours)
}

/// A value, or `null`.
pub(crate) fn nullable(value: Option<impl Into<Value>>) -> Value {
    value.map_or(Value::Null, Into::into)
}
