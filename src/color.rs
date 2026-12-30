//! `src/Utils/Color.php`.

/// `Constants::DEFAULT_COLOR`.
pub const DEFAULT: &str = "#d2d6de";

/// `Color::PALETTE`.
const PALETTE: [&str; 41] = [
    "#AAAAAA", "#DDDDDD", "#a972c9", "#9C27B0", "#673AB7", "#041fd1", "#5319e7", "#3F51B5",
    "#0074D9", "#2196F3", "#03A9F4", "#7FDBFF", "#39CCCC", "#00BCD4", "#006b75", "#009688",
    "#00bb32", "#4CAF50", "#3D9970", "#2ECC40", "#01FF70", "#8BC34A", "#CDDC39", "#FFDC00",
    "#FFC107", "#FF851B", "#FF9800", "#FF5722", "#f41a00", "#E91E63", "#85144b", "#b60205",
    "#FF4136", "#cc317c", "#F012BE", "#d82d80", "#B10DC9", "#e135f4", "#2d3748", "#4a5568",
    "#718096",
];

/// `getRandom($input)`: always the same color for a text. A byte that is no
/// ASCII character counts 0, because `mb_ord()` of it is `false`.
pub fn for_text(input: &str) -> &'static str {
    let sum: usize = input.bytes().filter(u8::is_ascii).map(usize::from).sum();
    PALETTE[sum % PALETTE.len()]
}

/// The six digits of a color, or those of the default color.
fn digits(color: &str) -> String {
    let default = DEFAULT.trim_start_matches('#');
    let Some(digits) = color.strip_prefix('#') else {
        return default.to_owned();
    };
    match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => digits.to_owned(),
        _ => default.to_owned(),
    }
}

/// `getFontContrastColor($color)`: black on a light color, white on a dark
/// one.
pub fn font_contrast(color: &str) -> &'static str {
    let digits = digits(color);
    // As `hexdec()`, which leaves out what is no digit.
    let part = |start: usize| {
        let bytes = digits.bytes().skip(start).take(2);
        bytes
            .filter_map(|digit| char::from(digit).to_digit(16))
            .fold(0, |value, digit| value * 16 + digit)
    };
    if part(0) * 299 + part(2) * 587 + part(4) * 114 >= 128_000 {
        "#000000"
    } else {
        "#ffffff"
    }
}
