//! `FocusController::parseMinutes()`: the length of a time of work or a break.

use php2rs_compatibility_tools::date::DateTimeImmutable;

const MINUTE: i64 = 60;
pub(crate) const MINUTE_IN_MILLISECONDS: i64 = MINUTE * 1_000;
/// `Number.MAX_SAFE_INTEGER` of a browser.
const LAST_MOMENT: i64 = 9_007_199_254_740_991;

/// A whole number of minutes that ends in a time which a browser can have.
pub(crate) fn parse(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let now = DateTimeImmutable::now().get_timestamp() * 1_000;
    let max = (LAST_MOMENT - now) / MINUTE_IN_MILLISECONDS;
    let minutes = text.parse().ok()?;
    (1..=max).contains(&minutes).then_some(minutes)
}

/// The moment after these minutes.
pub(crate) fn deadline(minutes: i64) -> i64 {
    DateTimeImmutable::now().get_timestamp() + minutes * MINUTE
}
