//! `src/Pdf/MPdfConverter.php`: makes a PDF file from HTML.
//!
//! Kimai uses mPDF. Here, `fulgur` makes the pages. It has no names for the
//! numbers of the pages in a header, so the headers and footers are files of
//! their own, and [`overlay`] puts them on the pages.
//!
//! The program never opens a file or an address that the HTML names. An image
//! must be in the HTML as `data:`.

mod letters;
mod markup;
mod overlay;

use std::collections::HashMap;
use std::fmt::Display;

use fulgur::tagging::PdfTag;
use fulgur::{AssetBundle, Engine, LayoutOutput, Margin, PageSize};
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

/// The points in a CSS pixel.
const PIXEL: f32 = 0.75;

/// A text with fewer lines is always on one page: two lines stay together at
/// the end of a page, and two at the start of the next one. A text in a
/// smaller table can get one more line.
const LONG_TEXT: usize = 3;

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

/// The right end and the bottom of the boxes, in points.
fn extent(layout: &LayoutOutput) -> (f32, f32) {
    let boxes = layout.geometry.values().flat_map(|place| &place.fragments);
    boxes.fold((0.0, 0.0), |(width, height), place| {
        let right = (place.x + place.width).in_pt().to_f32();
        let bottom = (place.y + place.height).in_pt().to_f32();
        (right.max(width), bottom.max(height))
    })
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

    /// The places of all boxes, on pages without a space above and below.
    fn layout(&self, document: &Document) -> Result<LayoutOutput, Thrown> {
        let layout = self.engine(0.0, 0.0).layout(&html(document)?);
        layout.map_err(failure)
    }

    /// The width and the height of what is in a document, in points.
    fn measure(&self, document: &Document) -> Result<(f32, f32), Thrown> {
        Ok(extent(&self.layout(document)?))
    }

    /// The cells that are higher than a page with this height.
    fn high_cells(&self, layout: &LayoutOutput, height: f32) -> Vec<usize> {
        let is_cell = |tag: &PdfTag| matches!(tag, PdfTag::Td | PdfTag::Th { .. });
        let boxes = layout.drawables.semantics.iter();
        let boxes = boxes.filter(|(_, entry)| is_cell(&entry.tag));
        let is_high = |(node, _)| {
            let place = layout.geometry.get(node);
            let parts = place.into_iter().flat_map(|place| &place.fragments);
            parts.map(|part| part.height.in_pt().to_f32()).sum::<f32>() > height
        };
        // The layout has no other names for the cells than their order.
        let cells = self.markup.cells().into_iter().zip(boxes.map(is_high));
        cells
            .filter_map(|(cell, high)| high.then_some(cell))
            .collect()
    }

    /// The texts that can be on two pages, with the height of a line in CSS
    /// pixels.
    fn long_texts(layout: &LayoutOutput, names: &HashMap<String, usize>) -> Vec<(usize, f32)> {
        let texts = layout.drawables.paragraphs.values();
        let texts = texts.filter(|text| text.lines.len() >= LONG_TEXT);
        let long = texts.filter_map(|text| {
            let element = names.get(text.id.as_deref()?)?;
            let heights = text.lines.iter().map(|line| line.height.to_f32() / PIXEL);
            Some((*element, heights.fold(0.0, f32::max)))
        });
        long.collect()
    }

    /// The tables that are wider than the page, with the ratio that makes
    /// them fit.
    fn wide_tables(&self, layout: &LayoutOutput) -> Result<Vec<(usize, f32)>, Thrown> {
        let available = self.size.width - 2.0 * self.side;
        let mut found = Vec::new();
        if extent(layout).0 <= available + ROUNDING {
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
    if source.contains(letters::PROPERTY) {
        letters::transform(&mut markup);
    }
    let size = options.size();
    let margins = options.margins;
    let edge = margins.side * POINTS;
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

    let (document, names) = markup.named();
    let layout = printer.layout(&document)?;
    let wide = printer.wide_tables(&layout)?;
    let high = printer.high_cells(&layout, size.height - top - bottom);
    let texts = Printer::long_texts(&layout, &names);
    // A line with a height that is no whole number of pixels can get lost
    // between two pages.
    for (element, height) in texts {
        let table = markup.table_of(element);
        let zoom = wide.iter().find(|(wide, _)| Some(*wide) == table);
        let zoom = zoom.map_or(1.0, |(_, ratio)| *ratio);
        let height = (height * zoom).round() / zoom;
        markup.add_style(element, &format!("line-height: {height}px"));
    }
    for (table, ratio) in wide {
        markup.add_style(table, &format!("zoom: {ratio}"));
    }
    // Only these cells can be on more than one page.
    for cell in high {
        markup.add_style(cell, "break-inside: auto");
    }

    let printer = Printer {
        markup: &markup,
        size,
        side: edge,
    };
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
