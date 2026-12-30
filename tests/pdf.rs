//! The PDF files, read again with another program than the one that makes them.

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
