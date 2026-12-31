//! `src/Twig/Runtime/QrCodeExtension.php`, with the picture that the library
//! `endroid/qr-code` makes.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use png::{BitDepth, ColorType, Encoder};
use qrcodegen::{DataTooLong, Mask, QrCode, QrCodeEcc, QrSegment, QrSegmentMode, Version};

/// The number of UTF-8 in the list of the character sets of a QR code.
const UTF_8: u32 = 26;
/// The number of the mask patterns.
const MASKS: u8 = 8;

/// How much of a QR code can be damaged.
#[derive(Clone, Copy, Debug)]
pub enum Correction {
    Medium,
    High,
}

/// Why there is no picture.
#[derive(Debug)]
pub enum Error {
    /// No QR code can hold so much data.
    TooLong(DataTooLong),
    /// A block would be smaller than a pixel.
    TooSmall,
    Picture(png::EncodingError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong(_) => f.write_str("Data too big"),
            Self::TooSmall => f.write_str(
                "Too much data: increase image dimensions or lower error correction level",
            ),
            Self::Picture(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<DataTooLong> for Error {
    fn from(error: DataTooLong) -> Self {
        Self::TooLong(error)
    }
}

impl From<png::EncodingError> for Error {
    fn from(error: png::EncodingError) -> Self {
        Self::Picture(error)
    }
}

/// A QR code with the place of its blocks in the picture.
#[derive(Debug)]
pub struct Picture {
    rows: Vec<Vec<bool>>,
    /// The pixels of one side of the picture.
    pub width: usize,
    /// The pixels between the border and the first block.
    pub left: usize,
    /// The pixels of one side of a block.
    pub block: usize,
    /// A picture in the center, of which `true` is a dark pixel.
    logo: Vec<Vec<bool>>,
}

/// The parts of a QR code with this text.
fn segments(text: &str) -> Vec<QrSegment> {
    if !text.is_empty() && QrSegment::is_numeric(text) {
        return vec![QrSegment::make_numeric(text)];
    }
    if !text.is_empty() && QrSegment::is_alphanumeric(text) {
        return vec![QrSegment::make_alphanumeric(text)];
    }
    vec![
        QrSegment::make_eci(UTF_8),
        QrSegment::make_bytes(text.as_bytes()),
    ]
}

/// The blocks of a code.
fn rows_of(code: &QrCode) -> Vec<Vec<bool>> {
    let row = |y| (0..code.size()).map(|x| code.get_module(x, y)).collect();
    (0..code.size()).map(row).collect()
}

/// `applyMaskPenaltyRule1Internal()`: long runs of one color.
fn runs(lines: &[Vec<bool>]) -> usize {
    let runs = lines
        .iter()
        .flat_map(|line| line.chunk_by(|one, other| one == other));
    runs.map(<[bool]>::len)
        .filter(|&length| length >= 5)
        .map(|length| length - 2)
        .sum()
}

/// `applyMaskPenaltyRule3()`: what looks like a corner of the code, with four
/// light blocks on one side.
fn corners(lines: &[Vec<bool>]) -> usize {
    const CORNER: [bool; 7] = [true, false, true, true, true, false, true];
    let is_light = |blocks: Option<&[bool]>| blocks.is_some_and(|blocks| !blocks.contains(&true));
    let count = |line: &Vec<bool>| {
        let places = line.windows(CORNER.len()).enumerate();
        let corners = places.filter(|(start, blocks)| {
            let end = start + CORNER.len();
            let before = start
                .checked_sub(4)
                .and_then(|before| line.get(before..*start));
            *blocks == CORNER && (is_light(line.get(end..end + 4)) || is_light(before))
        });
        corners.count()
    };
    40 * lines.iter().map(count).sum::<usize>()
}

/// `calculateMaskPenalty()`: how difficult a code is to read.
fn penalty(rows: &[Vec<bool>]) -> usize {
    let size = rows.len();
    let columns: Vec<Vec<bool>> = (0..size)
        .map(|x| rows.iter().map(|row| row[x]).collect())
        .collect();
    let squares = rows.windows(2).map(|pair| {
        let blocks = pair[0].windows(2).zip(pair[1].windows(2));
        let same = blocks.filter(|(above, below)| above == below && above[0] == above[1]);
        same.count()
    });
    let dark = rows.iter().flatten().filter(|&&is_dark| is_dark).count();
    // Ten for each 5 % of difference from one half.
    let balance = (2 * dark).abs_diff(size * size) * 10 / (size * size);
    runs(rows)
        + runs(&columns)
        + 3 * squares.sum::<usize>()
        + corners(rows)
        + corners(&columns)
        + 10 * balance
}

/// `Encoder::encode()`: the blocks of the code for a text. The library in PHP
/// has other rules for the version and the mask than the one here, so that
/// these are given.
fn encode(text: &str, correction: Correction) -> Result<Vec<Vec<bool>>, Error> {
    let level = match correction {
        Correction::Medium => QrCodeEcc::Medium,
        Correction::High => QrCodeEcc::High,
    };
    let segments = segments(text);
    let encode = |segments: &[QrSegment], version, mask| {
        let end = Version::MAX;
        QrCode::encode_segments_advanced(segments, level, version, end, Some(mask), false)
    };
    // It takes the next version when the data fills a code to the last bit.
    let mut longer = segments.clone();
    longer.push(QrSegment::new(QrSegmentMode::Eci, 0, Vec::new()));
    let version = encode(&longer, Version::MIN, Mask::new(0))?.version();
    let codes: Result<Vec<_>, _> = (0..MASKS)
        .map(|mask| encode(&segments, version, Mask::new(mask)))
        .collect();
    let codes = codes?;
    let rows = codes.iter().map(rows_of).min_by_key(|rows| penalty(rows));
    Ok(rows.unwrap_or_default())
}

impl Picture {
    /// The picture of a text with this size without the margin.
    ///
    /// # Errors
    ///
    /// The text is too long for a QR code or for the size.
    pub fn new(
        text: &str,
        correction: Correction,
        size: usize,
        margin: usize,
    ) -> Result<Self, Error> {
        let rows = encode(text, correction)?;
        let block = size.checked_div(rows.len()).unwrap_or_default();
        if block == 0 {
            return Err(Error::TooSmall);
        }
        let width = size + 2 * margin;
        let left = (width - block * rows.len()) / 2;
        Ok(Self {
            rows,
            width,
            left,
            block,
            logo: Vec::new(),
        })
    }

    /// The picture of a text without a margin, which has this size or is a
    /// little larger: `RoundBlockSizeModeEnlarge`.
    ///
    /// # Errors
    ///
    /// The text is too long for a QR code.
    pub fn enlarged(text: &str, correction: Correction, size: usize) -> Result<Self, Error> {
        let rows = encode(text, correction)?;
        let block = size.div_ceil(rows.len().max(1));
        let width = block * rows.len();
        Ok(Self {
            rows,
            width,
            left: 0,
            block,
            logo: Vec::new(),
        })
    }

    /// `addLogo()`: puts a square picture on the center of the code. `true` is
    /// a dark pixel.
    #[must_use]
    pub fn with_logo(mut self, logo: Vec<Vec<bool>>) -> Self {
        self.logo = logo;
        self
    }

    /// The blocks of the code, of which `true` is a dark one.
    pub fn rows(&self) -> &[Vec<bool>] {
        &self.rows
    }

    /// Whether a pixel of the picture is dark.
    fn is_dark(&self, x: usize, y: usize) -> bool {
        let start = self.width.saturating_sub(self.logo.len()) / 2;
        let in_logo = |pixel: usize| pixel.checked_sub(start);
        let row = in_logo(y).and_then(|row| self.logo.get(row));
        let pixel = row.zip(in_logo(x)).and_then(|(row, x)| row.get(x));
        if let Some(is_dark) = pixel {
            return *is_dark;
        }
        let place = |pixel: usize| Some(pixel.checked_sub(self.left)? / self.block);
        let row = place(y).and_then(|row| self.rows.get(row));
        let block = row.zip(place(x)).and_then(|(row, column)| row.get(column));
        block.copied().unwrap_or_default()
    }

    /// The picture as a PNG file in black and white.
    ///
    /// # Errors
    ///
    /// The picture is too large.
    pub fn png(&self) -> Result<Vec<u8>, Error> {
        let mut pixels = Vec::new();
        for y in 0..self.width {
            let line: Vec<_> = (0..self.width).map(|x| self.is_dark(x, y)).collect();
            // One bit for a pixel, of which 0 is black.
            pixels.extend(line.chunks(8).map(|pixels| {
                let pixels = pixels.iter().enumerate();
                pixels.fold(0xff_u8, |byte, (place, &is_dark)| {
                    byte & !(u8::from(is_dark) << (7 - place))
                })
            }));
        }
        let width = u32::try_from(self.width).map_err(|_| Error::TooSmall)?;
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, width, width);
        encoder.set_color(ColorType::Grayscale);
        encoder.set_depth(BitDepth::One);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        Ok(file)
    }

    /// `getDataUri()`: the PNG file as the address of a picture.
    ///
    /// # Errors
    ///
    /// See [`Picture::png`].
    pub fn data_uri(&self) -> Result<String, Error> {
        let file = STANDARD.encode(self.png()?);
        Ok(format!("data:image/png;base64,{file}"))
    }
}

/// `qrCodeDataUriFunction($data)`.
///
/// # Errors
///
/// The text is too long.
pub fn data_uri(text: &str) -> Result<String, Error> {
    Picture::new(text, Correction::Medium, 300, 10)?.data_uri()
}
