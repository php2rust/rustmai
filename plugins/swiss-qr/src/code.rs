//! `src/QrCode/QrCode.php` of the library `sprain/swiss-qr-bill` (Copyright (c)
//! Manuel Reinhard, MIT): the QR code with the Swiss cross.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kimai_rs::qr_code::{Correction, Error, Picture};
use php2rs_compatibility_tools::value::Thrown;
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, Event};

use crate::bill::Bill;

/// 46 mm with 300 pixels for each inch.
const SIZE: usize = 543;
/// 7 mm with 300 pixels for each inch.
const CROSS_SIZE: usize = 83;
/// The PNG file `assets/swiss-cross.optimized.png` of the library.
const CROSS: &str = include_str!("../assets/swiss-cross.txt");

fn exception(error: &Error) -> Thrown {
    Thrown::new("Exception", error.to_string(), 0)
}

/// The pixels of the cross, of which `true` is a dark one.
fn cross() -> Vec<Vec<bool>> {
    let (square, long, short) = (6..77, 18..65, 34..49);
    let row = |y| {
        let is_dark = |x| {
            let is_cross = long.contains(&x) && (33..47).contains(&y)
                || short.contains(&x) && (17..63).contains(&y);
            square.contains(&x) && square.contains(&y) && !is_cross
        };
        (0..CROSS_SIZE).map(is_dark).collect()
    };
    (0..CROSS_SIZE).map(row).collect()
}

/// The code of a payment.
///
/// # Errors
///
/// The data is too long.
pub fn picture(bill: &Bill) -> Result<Picture, Thrown> {
    let picture = Picture::enlarged(&bill.content(), Correction::Medium, SIZE);
    picture.map_err(|error| exception(&error))
}

/// The code with the cross as a PNG file.
///
/// # Errors
///
/// The picture is too large.
pub fn png(picture: Picture) -> Result<Vec<u8>, Thrown> {
    let picture = picture.with_logo(cross());
    picture.png().map_err(|error| exception(&error))
}

/// `SvgWriter`: the code with the cross as an SVG file.
///
/// # Errors
///
/// The file cannot be written.
pub fn svg(picture: &Picture) -> Result<String, Thrown> {
    let size = picture.width.to_string();
    let pixels = format!("{size}px");
    let view = format!("0 0 {size} {size}");
    let block = format!("{}.0000000000", picture.block);
    let mut events = vec![
        Event::Decl(BytesDecl::new("1.0", None, None)),
        Event::Text(quick_xml::events::BytesText::new("\n")),
        Event::Start(BytesStart::new("svg").with_attributes([
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("xmlns:xlink", "http://www.w3.org/1999/xlink"),
            ("version", "1.1"),
            ("width", &pixels),
            ("height", &pixels),
            ("viewBox", &view),
        ])),
        Event::Start(BytesStart::new("defs")),
        Event::Empty(BytesStart::new("rect").with_attributes([
            ("id", "block"),
            ("width", &block),
            ("height", &block),
            ("fill", "#000000"),
            ("fill-opacity", "1"),
        ])),
        Event::End(BytesEnd::new("defs")),
        Event::Empty(BytesStart::new("rect").with_attributes([
            ("x", "0"),
            ("y", "0"),
            ("width", &size),
            ("height", &size),
            ("fill", "#ffffff"),
            ("fill-opacity", "1"),
        ])),
    ];
    for (y, row) in picture.rows().iter().enumerate() {
        let dark = row.iter().enumerate().filter(|(_, is_dark)| **is_dark);
        events.extend(dark.map(|(x, _)| {
            let place = |number| format!("{}.0000000000", number * picture.block);
            Event::Empty(BytesStart::new("use").with_attributes([
                ("x", &*place(x)),
                ("y", &*place(y)),
                ("xlink:href", "#block"),
            ]))
        }));
    }
    let twice = picture.width.saturating_sub(CROSS_SIZE);
    let half = if twice % 2 == 0 { "" } else { ".5" };
    let place = format!("{}{half}", twice / 2);
    let cross_size = CROSS_SIZE.to_string();
    let address = format!("data:image/png;base64,{}", CROSS.trim_end());
    events.extend([
        Event::Empty(BytesStart::new("image").with_attributes([
            ("x", &*place),
            ("y", &place),
            ("width", &cross_size),
            ("height", &cross_size),
            ("preserveAspectRatio", "none"),
            ("xlink:href", &address),
        ])),
        Event::End(BytesEnd::new("svg")),
        Event::Text(quick_xml::events::BytesText::new("\n")),
    ]);
    let mut writer = Writer::new(Vec::new());
    for event in events {
        let result = writer.write_event(event);
        result.map_err(|error| Thrown::new("Exception", error.to_string(), 0))?;
    }
    let text = String::from_utf8(writer.into_inner());
    text.map_err(|error| Thrown::new("Exception", error.to_string(), 0))
}

/// The SVG file for the address of a picture in a page.
///
/// # Errors
///
/// See [`svg`].
pub fn encoded_svg(picture: &Picture) -> Result<String, Thrown> {
    Ok(STANDARD.encode(svg(picture)?))
}
