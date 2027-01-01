//! `Service/ChartColors.php`: colors for the parts of a chart that a person
//! can tell apart.

/// Colors for a light page, each with the one for a dark page.
const PALETTE: [[&str; 2]; 8] = [
    ["#2a78d6", "#3987e5"],
    ["#eb6834", "#d95926"],
    ["#1baf7a", "#199e70"],
    ["#eda100", "#c98500"],
    ["#e87ba4", "#d55181"],
    ["#008300", "#008300"],
    ["#4a3aa7", "#9085e9"],
    ["#e34948", "#e66767"],
];
/// The part with all small groups.
pub(crate) const OTHER: [&str; 2] = ["#8c8a85", "#8f8d86"];
/// The smallest distance of two colors, as a part of 100.
const LEAST_DISTANCE: f64 = 15.0;

/// `assign($colors)`: the own color of each group, or another one if it is too
/// near to one before it. Each has the color for a dark page too.
pub(crate) fn assign<'a>(colors: impl IntoIterator<Item = &'a str>) -> Vec<[String; 2]> {
    let mut used: Vec<[f64; 3]> = Vec::new();
    let colors = colors.into_iter().map(|color| {
        let pair = if is_distinct(color, &used) {
            [color, color]
        } else {
            let mut free = PALETTE.iter();
            let free = free.find(|[light, _]| is_distinct(light, &used));
            free.copied().unwrap_or(OTHER)
        };
        used.push(oklab(pair[0]));
        pair.map(ToOwned::to_owned)
    });
    colors.collect()
}

fn is_distinct(color: &str, used: &[[f64; 3]]) -> bool {
    let color = oklab(color);
    used.iter().all(|other| {
        let squares = color
            .iter()
            .zip(other)
            .map(|(one, other)| (one - other).powi(2));
        squares.sum::<f64>().sqrt() * 100.0 >= LEAST_DISTANCE
    })
}

/// The part of red, green or blue as light.
fn linear(digits: &str) -> Option<f64> {
    let value = f64::from(u8::from_str_radix(digits, 16).ok()?) / 255.0;
    Some(if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    })
}

/// The red, green and blue light of a color.
fn light(color: &str) -> Option<[f64; 3]> {
    let digits = color.trim_start_matches('#');
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let digits: String = match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => digits.to_owned(),
        _ => return None,
    };
    Some([
        linear(&digits[0..2])?,
        linear(&digits[2..4])?,
        linear(&digits[4..6])?,
    ])
}

fn product(row: [f64; 3], values: [f64; 3]) -> f64 {
    row[0] * values[0] + row[1] * values[1] + row[2] * values[2]
}

/// `toOklab($color)`: the color in the space
/// [Oklab](https://bottosson.github.io/posts/oklab/), where a distance is what
/// a person sees. A text that is no color is black.
fn oklab(color: &str) -> [f64; 3] {
    let Some(light) = light(color) else {
        return [0.0; 3];
    };
    let cones = [
        [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
        [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
        [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
    ]
    .map(|row| product(row, light).cbrt());
    [
        [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
        [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
        [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
    ]
    .map(|row| product(row, cones))
}
