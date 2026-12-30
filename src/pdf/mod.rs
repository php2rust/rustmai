//! `src/Pdf/MPdfConverter.php`: makes a PDF file from HTML.
//!
//! Kimai uses mPDF. Here, `fulgur` makes the pages. It has no names for the
//! numbers of the pages in a header, so the headers and footers are files of
//! their own, and [`overlay`] puts them on the pages.
//!
//! The program never opens a file or an address that the HTML names. An image
//! must be in the HTML as `data:`.

mod markup;
mod overlay;

use std::fmt::Display;

use fulgur::{AssetBundle, Engine, Margin, PageSize};
use lopdf::Document as File;
use php2rs_compatibility_tools::dom_html::{Document, save_html};
use php2rs_compatibility_tools::value::Thrown;

use self::markup::{Markup, Strip};
use crate::constants;

/// The points in a millimetre.
const POINTS: f32 = 72.0 / 25.4;

/// A box that is this much too wide, in points, still fits.
const ROUNDING: f32 = 0.5;

/// The lines of a table do not become thinner with it, so it must be somewhat
/// smaller than its texts need.
const NARROWER: f32 = 0.98;

/// The styles that each document gets.
const STYLES: &str = include_str!("mpdf.css");

/// The distances from the sides of the paper, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top: f32,
    pub bottom: f32,
    /// To the start of the header.
    pub header: f32,
    /// To the end of the footer.
    pub footer: f32,
    /// On the left and on the right.
    pub side: f32,
}

impl Default for Margins {
    fn default() -> Self {
        Self {
            top: 16.0,
            bottom: 16.0,
            header: 9.0,
            footer: 9.0,
            side: 15.0,
        }
    }
}

/// Where the text of a page starts and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Space {
    /// At the margin, also if the header is higher.
    #[default]
    Fixed,
    /// `setAutoTopMargin` and `setAutoBottomMargin` with `pad`: at the margin
    /// after the header and before the footer.
    Padded,
}

/// `PdfContext`: the options of a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// The name of the paper, such as `A4`, which is also used for a name
    /// that is not known.
    pub format: String,
    pub is_landscape: bool,
    pub margins: Margins,
    pub space: Space,
}

impl Options {
    /// The size of the paper.
    fn size(&self) -> PageSize {
        let size = PageSize::from_css_keyword(&self.format).unwrap_or(PageSize::A4);
        if self.is_landscape {
            return size.landscape();
        }
        size
    }
}

fn failure(error: impl Display) -> Thrown {
    Thrown::new("Exception", error.to_string(), 0)
}

/// The text of a document.
fn html(document: &Document) -> Result<String, Thrown> {
    let html = save_html(document, false).map_err(failure)?;
    String::from_utf8(html).map_err(failure)
}

/// Makes the files of one document.
struct Printer<'a> {
    markup: &'a Markup,
    size: PageSize,
    /// The space on the left and on the right, in points.
    side: f32,
}

impl Printer<'_> {
    fn engine(&self, top: f32, bottom: f32) -> Engine {
        let mut assets = AssetBundle::new();
        assets.add_css(STYLES);
        let mut engine = Engine::builder()
            .page_size(self.size)
            .margin(Margin {
                top,
                bottom,
                left: self.side,
                right: self.side,
            })
            .title(self.markup.title())
            .creator(constants::SOFTWARE)
            .assets(assets)
            .system_fonts(true);
        if let Some(language) = self.markup.language() {
            engine = engine.lang(language);
        }
        engine.build()
    }

    /// The width and the height of what is in a document, in points.
    fn measure(&self, document: &Document) -> Result<(f32, f32), Thrown> {
        let layout = self.engine(0.0, 0.0).layout(&html(document)?);
        let layout = layout.map_err(failure)?;
        let boxes = layout.geometry.values().flat_map(|place| &place.fragments);
        Ok(boxes.fold((0.0, 0.0), |(width, height), place| {
            let right = (place.x + place.width).in_pt().to_f32();
            let bottom = (place.y + place.height).in_pt().to_f32();
            (right.max(width), bottom.max(height))
        }))
    }

    /// The tables that are wider than the page, with the ratio that makes
    /// them fit.
    fn wide_tables(&self) -> Result<Vec<(usize, f32)>, Thrown> {
        let available = self.size.width - 2.0 * self.side;
        let mut found = Vec::new();
        if self.measure(&self.markup.body)?.0 <= available + ROUNDING {
            return Ok(found);
        }
        for table in self.markup.tables() {
            let (width, _) = self.measure(&self.markup.only(table))?;
            if width > available + ROUNDING {
                found.push((table, NARROWER * available / width));
            }
        }
        Ok(found)
    }

    /// Puts a header or footer on all pages, at a distance from the top.
    fn add(&self, file: &mut File, name: &str, strip: &Strip, top: f32) -> Result<(), Thrown> {
        let document = self.markup.repeated(strip, file.page_iter().count());
        let strips = self.engine(top, 0.0).render(&html(&document)?);
        let strips = File::load_mem(&strips.map_err(failure)?).map_err(failure)?;
        overlay::add(file, strips, name).map_err(failure)
    }
}

/// `convertToPdf($html, $options)`: the content of the file.
///
/// # Errors
///
/// The HTML has no text, or no font for it is installed.
pub fn convert(source: &str, options: &Options) -> Result<Vec<u8>, Thrown> {
    let mut markup = Markup::new(source).map_err(failure)?;
    let size = options.size();
    let margins = options.margins;
    let edge = margins.side * POINTS;
    let wide = Printer {
        markup: &markup,
        size,
        side: edge,
    }
    .wide_tables()?;
    for (table, ratio) in wide {
        markup.shrink(table, ratio);
    }
    let printer = Printer {
        markup: &markup,
        size,
        side: edge,
    };
    let height = |strip: &Option<Strip>| {
        let strip = strip.as_ref();
        let size = strip.map(|strip| printer.measure(&markup.repeated(strip, 1)));
        size.transpose().map(|size| size.map(|(_, height)| height))
    };
    let header = height(&markup.header)?;
    let footer = height(&markup.footer)?;
    let space = |margin: f32, distance: f32, height: Option<f32>| match (options.space, height) {
        (Space::Padded, Some(height)) => height + (distance + margin) * POINTS,
        _ => margin * POINTS,
    };
    let top = space(margins.top, margins.header, header);
    let bottom = space(margins.bottom, margins.footer, footer);
    let pages = printer.engine(top, bottom).render(&html(&markup.body)?);
    let mut file = File::load_mem(&pages.map_err(failure)?).map_err(failure)?;
    if let Some(strip) = &markup.header {
        printer.add(&mut file, "Header", strip, margins.header * POINTS)?;
    }
    if let (Some(strip), Some(height)) = (&markup.footer, footer) {
        let top = size.height - margins.footer * POINTS - height;
        printer.add(&mut file, "Footer", strip, top)?;
    }
    file.prune_objects();
    let mut content = Vec::new();
    file.save_to(&mut content).map_err(failure)?;
    Ok(content)
}
