//! `Sync/CssColors.php`: the names of the colours, which `COLOR` of an event
//! wants.

/// Each line has a name and its colour.
const COLORS: &str = include_str!("colors.txt");

/// The three parts of a colour such as `f0f8ff`.
fn parts(digits: &str) -> Option<[i64; 3]> {
    let color = i64::from_str_radix(digits, 16).ok()?;
    Some([color >> 16, color >> 8 & 0xff, color & 0xff])
}

/// `nearest($hex)`: the name of the nearest colour to `#rrggbb` or `#rgb`.
pub(crate) fn nearest(color: &str) -> Option<&'static str> {
    let digits = color.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let wanted = match digits.len() {
        3 => parts(
            &digits
                .chars()
                .flat_map(|digit| [digit, digit])
                .collect::<String>(),
        ),
        6 => parts(digits),
        _ => None,
    }?;
    let colors = COLORS.lines().filter_map(|line| {
        let (name, digits) = line.split_once(' ')?;
        let distance = parts(digits)?.into_iter().zip(wanted);
        let distance: i64 = distance.map(|(one, other)| (one - other).pow(2)).sum();
        Some((distance, name))
    });
    let nearest = colors.min_by_key(|(distance, _)| *distance);
    nearest.map(|(_, name)| name)
}
