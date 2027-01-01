//! `Color/Oklab.php`: colors in the space Oklab, where the distance of two
//! colors is that which a person sees.

use std::f64::consts::PI;
use std::fmt::{self, Display, Formatter};

/// `L`, `a` and `b`.
pub(crate) type Lab = [f64; 3];
type Rgb = [f64; 3];

/// A color with less chroma is gray.
pub(crate) const GRAY_CHROMA: f64 = 0.04;
const RGB_TO_LMS: [[f64; 3]; 3] = [
    [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
    [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
    [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
];
const LMS_TO_LAB: [[f64; 3]; 3] = [
    [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
    [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
    [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
];
const LAB_TO_LMS: [[f64; 3]; 3] = [
    [1.0, 0.396_337_777_4, 0.215_803_757_3],
    [1.0, -0.105_561_345_8, -0.063_854_172_8],
    [1.0, -0.089_484_177_5, -1.291_485_548_0],
];
const LMS_TO_RGB: [[f64; 3]; 3] = [
    [4.076_741_662_1, -3.307_711_591_3, 0.230_969_929_2],
    [-1.268_438_004_6, 2.609_757_401_1, -0.341_319_396_5],
    [-0.004_196_086_3, -0.703_418_614_7, 1.707_614_701_0],
];
/// The largest step of the chroma on the way into the colors of a screen.
const CHROMA_STEP: f64 = 0.005;

/// How a person sees the linear colors who has one kind of cone less.
const DEUTAN: [Rgb; 3] = [
    [0.29275, 0.70725, 0.0],
    [0.29275, 0.70725, 0.0],
    [-0.02234, 0.02234, 1.0],
];
const PROTAN: [Rgb; 3] = [
    [0.11238, 0.88762, 0.0],
    [0.11238, 0.88762, 0.0],
    [0.00401, -0.00401, 1.0],
];

/// A color in the form `#rrggbb`. The order is that of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Hex([u8; 3]);

impl Hex {
    /// `GraphBuilder::NO_COLOR`.
    pub(crate) const NONE: Self = Self([0xd2, 0xd6, 0xde]);

    /// `normalizeHex($hex)`: also `#rgb`, in any case and with spaces around.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let is_space = |character| matches!(character, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0b');
        let digits = text.trim_matches(is_space).strip_prefix('#')?;
        let digits = digits
            .chars()
            .map(|digit| {
                digit
                    .to_digit(16)
                    .and_then(|digit| u8::try_from(digit).ok())
            })
            .collect::<Option<Vec<u8>>>()?;
        match *digits.as_slice() {
            [red, green, blue] => Some(Self([red, green, blue].map(|digit| digit * 17))),
            [_, _, _, _, _, _] => {
                let part = |index| digits[index] * 16 + digits[index + 1];
                Some(Self([0, 2, 4].map(part)))
            }
            _ => None,
        }
    }

    /// `fromHex($hex)`.
    pub(crate) fn lab(self) -> Lab {
        let linear = self.0.map(|part| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        });
        from_linear_rgb(linear)
    }

    /// `toHex($lab)`: the nearest color of a screen.
    pub(crate) fn of(lab: Lab) -> Self {
        Self(to_linear_rgb(lab).map(|part| {
            let part = part.clamp(0.0, 1.0);
            let part = if part <= 0.003_130_8 {
                12.92 * part
            } else {
                1.055 * part.powf(1.0 / 2.4) - 0.055
            };
            byte(part.clamp(0.0, 1.0) * 255.0)
        }))
    }
}

impl Display for Hex {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(formatter, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// A number from 0 to 255 without its fraction.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the number is from 0 to 255"
)]
fn byte(part: f64) -> u8 {
    part.round() as u8
}

/// `fromLch($l, $c, $h)`.
fn from_lch(lightness: f64, chroma: f64, hue: f64) -> Lab {
    let angle = hue / 180.0 * PI;
    [lightness, chroma * angle.cos(), chroma * angle.sin()]
}

/// `toLch($lab)`: the lightness, the chroma, and the hue from 0 to 360.
pub(crate) fn to_lch([lightness, a, b]: Lab) -> [f64; 3] {
    let hue = b.atan2(a) / PI * 180.0;
    let hue = if hue < 0.0 { hue + 360.0 } else { hue };
    [lightness, (a.powf(2.0) + b.powf(2.0)).sqrt(), hue]
}

/// `inGamut($lab)`: a screen can show the color.
fn is_in_gamut(lab: Lab) -> bool {
    let is_valid = |part: f64| (-0.0001..=1.0001).contains(&part);
    to_linear_rgb(lab).into_iter().all(is_valid)
}

/// `fromLchInGamut($l, $c, $h)`: with less chroma if a screen cannot show the
/// color.
pub(crate) fn from_lch_in_gamut(lightness: f64, mut chroma: f64, hue: f64) -> Lab {
    let mut lab = from_lch(lightness, chroma, hue);
    while !is_in_gamut(lab) && chroma > CHROMA_STEP {
        chroma -= CHROMA_STEP;
        lab = from_lch(lightness, chroma, hue);
    }
    lab
}

/// `distance($a, $b)`.
pub(crate) fn distance(one: Lab, other: Lab) -> f64 {
    let [l, a, b] = [0, 1, 2].map(|part| one[part] - other[part]);
    100.0 * (l * l + a * a + b * b).sqrt()
}

/// `hueDistance($a, $b)`.
pub(crate) fn hue_distance(one: f64, other: f64) -> f64 {
    let distance = (one - other).abs() % 360.0;
    if distance > 180.0 {
        360.0 - distance
    } else {
        distance
    }
}

/// A color as all persons see it, and as color-blind persons see it if the
/// settings ask for that.
#[derive(Debug, Clone)]
pub(crate) struct Variants(Vec<Lab>);

impl Variants {
    pub(crate) fn of(color: Hex, is_color_blind: bool) -> Self {
        let lab = color.lab();
        let mut variants = vec![lab];
        if is_color_blind {
            variants.extend([&DEUTAN, &PROTAN].map(|matrix| simulate(lab, matrix)));
        }
        Self(variants)
    }

    /// The color as most persons see it.
    pub(crate) fn normal(&self) -> Lab {
        self.0[0]
    }

    /// `minDistance($a, $b)`.
    pub(crate) fn distance(&self, other: &Self) -> f64 {
        let pairs = self.0.iter().zip(&other.0);
        pairs
            .map(|(one, other)| distance(*one, *other))
            .fold(f64::INFINITY, f64::min)
    }
}

/// `simulate($lab, $deficiency)`.
fn simulate(lab: Lab, matrix: &[Rgb; 3]) -> Lab {
    let rgb = to_linear_rgb(lab).map(|part| part.clamp(0.0, 1.0));
    from_linear_rgb(multiply(matrix, rgb))
}

fn multiply(matrix: &[[f64; 3]; 3], [first, second, third]: [f64; 3]) -> [f64; 3] {
    #[expect(
        clippy::suboptimal_flops,
        reason = "`mul_add()` rounds in another way than PHP"
    )]
    matrix.map(|[one, two, three]| one * first + two * second + three * third)
}

fn from_linear_rgb(rgb: Rgb) -> Lab {
    multiply(&LMS_TO_LAB, multiply(&RGB_TO_LMS, rgb).map(cube_root))
}

fn to_linear_rgb(lab: Lab) -> Rgb {
    let lms = multiply(&LAB_TO_LMS, lab).map(|part| part.powf(3.0));
    multiply(&LMS_TO_RGB, lms)
}

/// As the original, which has no `cbrt()`.
#[expect(
    clippy::imprecise_flops,
    reason = "`cbrt()` can give another last digit"
)]
fn cube_root(number: f64) -> f64 {
    if number < 0.0 {
        -(-number).powf(1.0 / 3.0)
    } else {
        number.powf(1.0 / 3.0)
    }
}
