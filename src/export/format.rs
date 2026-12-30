//! `src/Export/Package/CellFormatter/*.php` and `src/Utils/StringHelper.php`:
//! the values of the cells.

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_float;

/// `TextFormatter::MAX_CHARACTERS_PER_CELL`: the limit of Excel.
const MAX_CHARACTERS: usize = 32767;

/// `StringHelper::DDE_PAYLOADS`: with these characters a text can be a
/// formula.
const FORMULA_STARTS: [char; 7] = ['=', '-', '@', '+', '\t', '\n', '\r'];

/// `(float) number_format($value, 2, '.', '')`.
pub fn two_decimals(value: f64) -> f64 {
    // The addition makes 0 of -0.
    round(value, 2) + 0.0
}

/// `Duration::formatDecimal($seconds)`: the hours.
pub fn hours(seconds: i64) -> f64 {
    two_decimals(to_float(&Value::Int(seconds)) / 3600.0)
}

/// `DurationPlainFormatter`.
pub fn duration(seconds: i64, shows_seconds: bool) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let rest = seconds.unsigned_abs();
    let (hours, minutes, rest) = (rest / 3600, rest / 60 % 60, rest % 60);
    if shows_seconds {
        format!("{sign}{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{sign}{hours}:{minutes:02}")
    }
}

/// `TextFormatter`: a text that fits in a cell.
pub fn harmless_text(text: &str) -> String {
    let text = sanitize(text);
    text.chars().take(MAX_CHARACTERS).collect()
}

/// `StringHelper::sanitizeDDE()`: a spreadsheet program must not execute a
/// text that a user wrote.
pub fn sanitize(text: &str) -> String {
    let is_formula = text.starts_with(FORMULA_STARTS) || text.to_ascii_uppercase().contains("DDE");
    let prefix = if is_formula { "' " } else { "" };
    format!("{prefix}{text}")
}
