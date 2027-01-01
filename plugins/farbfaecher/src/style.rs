//! `Color/ColorStyle.php`, `Color/CandidatePalette.php` and
//! `Color/Candidate.php`: the colors that the plugin can suggest. They come
//! from the whole range of colors, or are near the colors of the settings.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use php2rs_compatibility_tools::value::numeric::round;

use crate::oklab::{GRAY_CHROMA, Hex, Lab, distance, from_lch_in_gamut, hue_distance, to_lch};

const FREE_LIGHTNESS: [f64; 5] = [0.45, 0.55, 0.65, 0.75, 0.85];
const FREE_CHROMA: [f64; 3] = [0.08, 0.14, 0.20];
const FREE_STEP: f64 = 8.0;
const CUSTOMER_LIGHTNESS: [f64; 2] = [0.58, 0.68];
const CUSTOMER_CHROMA: [f64; 1] = [0.16];
const CUSTOMER_STEP: f64 = 3.0;
const SECTOR_STEP: f64 = 3.0;
/// The hues near a color of the settings, in degrees.
const ANCHOR_JITTER: [f64; 5] = [-6.0, -3.0, 0.0, 3.0, 6.0];
const CHROMA_FACTORS: [f64; 3] = [0.6, 0.8, 1.0];
const CUSTOMER_FACTORS: [f64; 2] = [0.8, 1.0];
/// With fewer colors in the settings, the plugin uses the whole range.
const MIN_ANCHORS: usize = 3;
const MIN_LIGHTNESS: f64 = 0.40;
const MAX_LIGHTNESS: f64 = 0.88;
/// The smallest range of the lightness.
const LIGHTNESS_RANGE: f64 = 0.2;
const MIN_SECTOR_COLORS: usize = 3;

/// A color that the plugin can suggest.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate {
    pub(crate) hex: Hex,
    pub(crate) lab: Lab,
}

impl Candidate {
    pub(crate) fn new(hex: Hex) -> Self {
        Self {
            hex,
            lab: hex.lab(),
        }
    }

    fn chroma(&self) -> f64 {
        to_lch(self.lab)[1]
    }

    fn hue(&self) -> f64 {
        to_lch(self.lab)[2]
    }
}

/// The hues, the lightness and the chroma of a palette, as bits.
type PaletteKey = [Vec<u64>; 3];

/// `CandidatePalette`: it makes a palette one time, and hues that are the same
/// with two decimals are the same palette.
#[derive(Debug, Default)]
struct Palettes(RefCell<HashMap<PaletteKey, Vec<Candidate>>>);

impl Palettes {
    /// `atHues($hues, $lightness, $chroma)`.
    fn at_hues(&self, hues: &[f64], lightness: &[f64], chroma: &[f64]) -> Vec<Candidate> {
        let bits = |numbers: &[f64]| numbers.iter().map(|number| number.to_bits()).collect();
        let rounded: Vec<_> = hues.iter().map(|hue| round(*hue, 2)).collect();
        let key = [bits(&rounded), bits(lightness), bits(chroma)];
        if let Some(known) = self.0.borrow().get(&key) {
            return known.clone();
        }
        let mut palette = Vec::new();
        for hue in hues {
            let hue = (hue + 720.0) % 360.0;
            for lightness in lightness {
                let colors = chroma.iter();
                palette.extend(
                    colors.map(|chroma| Hex::of(from_lch_in_gamut(*lightness, *chroma, hue))),
                );
            }
        }
        let palette = unique(palette.into_iter().map(Candidate::new));
        self.0.borrow_mut().insert(key, palette.clone());
        palette
    }
}

/// Each color one time, at its first place.
fn unique(colors: impl IntoIterator<Item = Candidate>) -> Vec<Candidate> {
    let mut seen = HashSet::new();
    let colors = colors.into_iter();
    colors.filter(|color| seen.insert(color.hex)).collect()
}

/// The multiples of a step from `first` to `last` steps.
fn hues(first: f64, last: f64, step: f64) -> Vec<f64> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a hue is at most some hundred degrees"
    )]
    let [first, last] = [first as i32, last as i32];
    (first..=last)
        .map(|number| f64::from(number) * step)
        .collect()
}

/// `ColorStyle`.
#[derive(Debug, Default)]
pub(crate) struct ColorStyle {
    lightness: Vec<f64>,
    /// The colors of the settings that are not gray, by their hue.
    anchors: Vec<Candidate>,
    /// The hue and the chroma of each of them.
    chroma_by_hue: Vec<(f64, f64)>,
    /// All colors, if the settings limit their number.
    fixed: Option<Vec<Candidate>>,
    palettes: Palettes,
}

impl ColorStyle {
    /// `free()`.
    pub(crate) fn free() -> Self {
        Self {
            lightness: FREE_LIGHTNESS.into(),
            ..Self::default()
        }
    }

    /// `fromPalette($hexColors)`.
    pub(crate) fn from_palette(colors: impl IntoIterator<Item = Hex>) -> Self {
        let mut anchors = unique(colors.into_iter().map(Candidate::new));
        anchors.retain(|anchor| anchor.chroma() >= GRAY_CHROMA);
        if anchors.len() < MIN_ANCHORS {
            return Self::free();
        }
        anchors.sort_by(|one, other| one.hue().total_cmp(&other.hue()));
        let lightness = lightness_range(anchors.iter().map(|anchor| anchor.lab[0]));
        let chroma_by_hue = anchors.iter().map(|color| (color.hue(), color.chroma()));
        Self {
            lightness,
            chroma_by_hue: chroma_by_hue.collect(),
            anchors,
            ..Self::default()
        }
    }

    /// `isThemed()`: the colors come from the settings.
    pub(crate) const fn is_themed(&self) -> bool {
        !self.anchors.is_empty()
    }

    /// `withSize($size)`: only so many colors, as different as possible.
    pub(crate) fn with_size(self, size: usize) -> Self {
        if size == 0 {
            return self;
        }
        let pool = [self.anchors.clone(), self.all(), self.customers()].concat();
        let pool = unique(pool);
        let seeds = self.anchors.len().max(1);
        let mut nearest = vec![f64::INFINITY; pool.len()];
        let mut chosen: Vec<usize> = Vec::new();
        while chosen.len() < size.min(pool.len()) {
            let limit = if chosen.len() < seeds {
                seeds
            } else {
                pool.len()
            };
            let next = farthest(&nearest[..limit], &chosen);
            chosen.push(next);
            for (nearest, color) in nearest.iter_mut().zip(&pool) {
                *nearest = nearest.min(distance(color.lab, pool[next].lab));
            }
        }
        let fixed = chosen.into_iter().map(|index| pool[index]).collect();
        Self {
            fixed: Some(fixed),
            ..self
        }
    }

    /// `colors()`: all colors if their number has a limit, else none.
    pub(crate) fn limited(&self) -> &[Candidate] {
        self.fixed.as_deref().unwrap_or_default()
    }

    /// `all()`.
    pub(crate) fn all(&self) -> Vec<Candidate> {
        if let Some(fixed) = &self.fixed {
            return fixed.clone();
        }
        if !self.is_themed() {
            return self.around(FREE_STEP, &self.lightness, &FREE_CHROMA);
        }
        self.with_anchors(&self.at_hues(&self.near_anchors(), &CHROMA_FACTORS))
    }

    /// `customers()`: the colors for customers, which are strong.
    pub(crate) fn customers(&self) -> Vec<Candidate> {
        if let Some(fixed) = &self.fixed {
            return fixed.clone();
        }
        if !self.is_themed() {
            return self.around(CUSTOMER_STEP, &CUSTOMER_LIGHTNESS, &CUSTOMER_CHROMA);
        }
        self.with_anchors(&self.at_hues(&self.near_anchors(), &CUSTOMER_FACTORS))
    }

    /// `sector($hueFrom, $hueTo)`.
    pub(crate) fn sector(&self, from: f64, to: f64) -> Vec<Candidate> {
        if let Some(fixed) = &self.fixed {
            return fixed_sector(fixed, from, to);
        }
        let first = (from / SECTOR_STEP).ceil();
        let last = (to / SECTOR_STEP).floor();
        if self.is_themed() {
            return self.at_hues(&hues(first, last, SECTOR_STEP), &CHROMA_FACTORS);
        }
        let hues = hues(first, last.max(first), SECTOR_STEP);
        self.palettes.at_hues(&hues, &self.lightness, &FREE_CHROMA)
    }

    /// `CandidatePalette::generate()` for all hues.
    fn around(&self, step: f64, lightness: &[f64], chroma: &[f64]) -> Vec<Candidate> {
        let hues = hues(0.0, (360.0 / step).ceil() - 1.0, step);
        self.palettes.at_hues(&hues, lightness, chroma)
    }

    /// `chromaAt($hue)`: between those of the two nearest colors of the
    /// settings.
    fn chroma_at(&self, hue: f64) -> f64 {
        let hue = (hue + 720.0) % 360.0;
        let known = &self.chroma_by_hue;
        let following = known.iter().cycle().skip(1);
        for ((begin, chroma), (end, next)) in known.iter().zip(following) {
            let end = if end > begin { *end } else { end + 360.0 };
            let at = if hue >= *begin { hue } else { hue + 360.0 };
            if at >= *begin && at <= end {
                let part = if end - begin < 0.001 {
                    0.0
                } else {
                    (at - begin) / (end - begin)
                };
                return GRAY_CHROMA.max(chroma + (next - chroma) * part);
            }
        }
        known
            .first()
            .map_or(GRAY_CHROMA, |(_, chroma)| GRAY_CHROMA.max(*chroma))
    }

    /// `atHues($hues, $lightness, $factors)`.
    fn at_hues(&self, hues: &[f64], factors: &[f64]) -> Vec<Candidate> {
        unique(hues.iter().flat_map(|hue| {
            let chroma = factors.iter();
            let chroma = chroma.map(|factor| round(factor * self.chroma_at(*hue), 3));
            let chroma: Vec<_> = chroma.collect();
            self.palettes.at_hues(&[*hue], &self.lightness, &chroma)
        }))
    }

    /// `jitteredHues()`.
    fn near_anchors(&self) -> Vec<f64> {
        let hues = self.chroma_by_hue.iter();
        hues.flat_map(|(hue, _)| ANCHOR_JITTER.map(|offset| hue + offset))
            .collect()
    }

    /// `withAnchors($candidates)`: the colors of the settings come first.
    fn with_anchors(&self, candidates: &[Candidate]) -> Vec<Candidate> {
        unique(self.anchors.iter().chain(candidates).copied())
    }
}

/// `farthest($nearest, $limit, $chosen)`: the color with the largest distance
/// from those that are chosen.
fn farthest(nearest: &[f64], chosen: &[usize]) -> usize {
    let mut best = (0, -1.0);
    for (index, distance) in nearest.iter().enumerate() {
        if *distance > best.1 && !chosen.contains(&index) {
            best = (index, *distance);
        }
    }
    best.0
}

/// `fixedSector($hueFrom, $hueTo)`.
fn fixed_sector(fixed: &[Candidate], from: f64, to: f64) -> Vec<Candidate> {
    let center = f64::midpoint(from, to);
    let half_width = (to - from) / 2.0;
    let distance = |color: &Candidate| hue_distance(color.hue(), center);
    let colors = fixed.iter().copied();
    let mut colors: Vec<_> = colors
        .filter(|color| color.chroma() >= GRAY_CHROMA)
        .collect();
    let inside = colors.iter().filter(|color| distance(color) <= half_width);
    let inside: Vec<_> = inside.copied().collect();
    if inside.len() >= MIN_SECTOR_COLORS {
        return inside;
    }
    colors.sort_by(|one, other| distance(one).total_cmp(&distance(other)));
    colors.truncate(MIN_SECTOR_COLORS);
    colors
}

/// `lightnessRange($values)`: five levels.
fn lightness_range(values: impl Iterator<Item = f64> + Clone) -> Vec<f64> {
    let mut min = MIN_LIGHTNESS.max(values.clone().fold(f64::INFINITY, f64::min));
    let mut max = MAX_LIGHTNESS.min(values.fold(f64::NEG_INFINITY, f64::max));
    if max - min < LIGHTNESS_RANGE {
        let center = f64::midpoint(min, max);
        min = MIN_LIGHTNESS.max(center - LIGHTNESS_RANGE / 2.0);
        max = MAX_LIGHTNESS.min(center + LIGHTNESS_RANGE / 2.0);
    }
    let levels = [0.0, 1.0, 2.0, 3.0, 4.0];
    let level = |level| round(min + (max - min) * level / 4.0, 3);
    levels.map(level).into()
}
