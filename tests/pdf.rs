//! The PDF files, read again with another program than the one that makes them.

use std::path::Path;

use fulgur::inspect::{TextItem, inspect};
use kimai_rs::pdf::{Options, convert};
use lopdf::{Document, Object};
use rstest::{fixture, rstest};

const PAGES: &str = include_str!("pdf/pages.html");

fn file(html: &str, options: &Options) -> Document {
    Document::load_mem(&convert(html, options).unwrap()).unwrap()
}

/// The width and the height of the first page, in points.
fn paper(file: &Document) -> [i64; 2] {
    let page = file.page_iter().next().unwrap();
    let mut node = file.get_dictionary(page).unwrap();
    while !node.has(b"MediaBox") {
        let parent = node.get(b"Parent").unwrap().as_reference().unwrap();
        node = file.get_dictionary(parent).unwrap();
    }
    let sides = node.get(b"MediaBox").unwrap().as_array().unwrap();
    let points = |side: &Object| format!("{:.0}", side.as_float().unwrap());
    [2, 3].map(|side| points(&sides[side]).parse().unwrap())
}

#[fixture]
fn pages() -> Document {
    file(PAGES, &Options::default())
}

#[rstest]
#[case::a4("A4", false, [595, 842])]
#[case::landscape("A4", true, [842, 595])]
#[case::a5("A5", false, [420, 595])]
#[case::letter("Letter", false, [612, 792])]
#[case::unknown("B99", false, [595, 842])]
fn size_of_the_paper(#[case] format: &str, #[case] is_landscape: bool, #[case] size: [i64; 2]) {
    let options = Options {
        format: format.to_owned(),
        is_landscape,
        ..Options::default()
    };
    assert_eq!(paper(&file(PAGES, &options)), size);
}

#[rstest]
#[case::first(1, "First")]
#[case::second(2, "Second")]
fn text_of_a_page(pages: Document, #[case] page: u32, #[case] text: &str) {
    assert_eq!(pages.extract_text(&[page]).unwrap().trim(), text);
}

/// The header and the footer are drawings on the page.
#[rstest]
fn headers_and_footers(pages: Document) {
    let drawings = pages.page_iter().map(|page| {
        let page = pages.get_dictionary(page).unwrap();
        let resources = pages.dereference(page.get(b"Resources").unwrap());
        let resources = resources.unwrap().1.as_dict().unwrap();
        let drawings = pages.dereference(resources.get(b"XObject").unwrap());
        drawings.unwrap().1.as_dict().unwrap().len()
    });
    assert_eq!(drawings.collect::<Vec<_>>(), [2, 2]);
}

#[rstest]
fn title(pages: Document) {
    let information = pages.trailer.get(b"Info").unwrap().as_reference().unwrap();
    let information = pages.get_dictionary(information).unwrap();
    let title = information.get(b"Title").unwrap();
    assert_eq!(lopdf::decode_text_string(title).unwrap(), "Two pages");
}

#[test]
fn no_file_of_the_computer() {
    let html = format!(
        "<p>Text</p><img src=\"file://{}/Cargo.toml\">",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = file(&html, &Options::default()).extract_text(&[1]).unwrap();
    assert_eq!(text.trim(), "Text");
}

/// `fulgur` moved only some cells of a row to the next page, and wrote the
/// next row over them.
#[test]
fn no_row_is_on_another_row() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rows.pdf");
    let content = convert(include_str!("pdf/rows.html"), &Options::default());
    std::fs::write(&path, content.unwrap()).unwrap();
    // The first column has two lines in each row.
    let texts = inspect(&path).unwrap().text_items;
    let first = |text: &&TextItem| text.x < 60.0;
    let lines: Vec<_> = texts.iter().filter(first).collect();
    let is_same_place =
        |a: &TextItem, b: &TextItem| a.page == b.page && (a.y - b.y).abs() < a.font_size;
    let mut rest = lines.iter().enumerate();
    let is_free =
        |(count, line): (usize, &&TextItem)| lines[..count].iter().all(|a| !is_same_place(a, line));
    assert!(lines.len() > 120 && rest.all(is_free));
}

/// `fulgur` lost the last line of a page.
#[rstest]
#[case::cell("Line")]
#[case::paragraph("Text")]
fn a_long_text_keeps_all_lines(#[case] name: &str) {
    let file = file(include_str!("pdf/long.html"), &Options::default());
    let pages: Vec<_> = file.get_pages().into_keys().collect();
    let text = file.extract_text(&pages).unwrap();
    let words: Vec<_> = text.split_whitespace().collect();
    let lines = (0..150).map(|line| format!("{name}{line}"));
    let missing = lines.filter(|line| !words.contains(&line.as_str()));
    assert_eq!(missing.collect::<Vec<_>>(), [""; 0]);
}

/// `fulgur` does not know `text-transform`; mPDF does.
#[rstest]
#[case::upper("h2 { text-transform: uppercase }", "ÄRA <em>of</em>", "ÄRA OF")]
#[case::inherited("body { text-transform: uppercase }", "days", "DAYS")]
#[case::lower("h2 { text-transform: lowercase }", "DAYS", "days")]
#[case::words("h2 { text-transform: capitalize }", "two days", "Two Days")]
#[case::inner(
    "h2 { text-transform: uppercase } em { text-transform: none }",
    "a <em>b</em> c",
    "A b C"
)]
#[case::block_in_a_cell(
    "div, span { text-transform: uppercase }",
    "<table><tr><td><div>a</div><span>b</span></td></tr></table>",
    "a B"
)]
#[case::cell(
    "td { text-transform: uppercase }",
    "<table><tr><td><div>a</div></td></tr></table>",
    "A"
)]
fn letters_of_a_style(#[case] style: &str, #[case] text: &str, #[case] shown: &str) {
    let html =
        format!("<html><head><style>{style}</style></head><body><h2>{text}</h2></body></html>");
    let text = file(&html, &Options::default()).extract_text(&[1]).unwrap();
    assert_eq!(text.split_whitespace().collect::<Vec<_>>().join(" "), shown);
}

/// The text of the file has the mark, so that a reader can search and copy it.
#[test]
fn a_mark_after_its_letter() {
    let html = "<html><body><p>Gru\u{308}\u{df}e, U\u{308}berweisung</p></body></html>";
    let text = file(html, &Options::default()).extract_text(&[1]).unwrap();
    assert_eq!(text.trim(), "Gr\u{fc}\u{df}e, \u{dc}berweisung");
}
