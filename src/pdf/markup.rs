//! The tags of mPDF in a document: headers and footers.
//!
//! The templates put them in a comment, `<!--mpdf ... mpdf-->`, that only
//! mPDF reads.

use std::collections::HashMap;

use php2rs_compatibility_tools::dom_html::{Attribute, Document, Kind, LoadError, load_html};
use unicode_normalization::UnicodeNormalization;

/// The start and the end of a comment for mPDF.
const MARKER: &str = "mpdf";

/// The number of a page in a header or footer.
const PAGE: &str = "{PAGENO}";

/// The count of all pages in a header or footer.
const PAGES: &str = "{nb}";

/// Reads HTML of any language. A letter and its mark become one sign, because
/// the text of the PDF file would lose a mark that stands alone.
///
/// # Errors
///
/// There is no text.
pub fn parse(html: &str) -> Result<Document, LoadError> {
    // The parser takes only ASCII letters.
    let mut source = String::with_capacity(html.len());
    for letter in html.nfc() {
        if letter.is_ascii() {
            source.push(letter);
        } else {
            source.push_str("&#");
            source.push_str(&u32::from(letter).to_string());
            source.push(';');
        }
    }
    load_html(source.as_bytes())
}

/// A document without the tags of mPDF, and what they said.
#[derive(Debug)]
pub struct Markup {
    /// The text of the pages.
    pub body: Document,
    pub header: Option<Strip>,
    pub footer: Option<Strip>,
}

/// A header or a footer.
#[derive(Debug, Clone)]
pub struct Strip {
    source: Document,
    element: usize,
}

/// The headers and footers that a document defines and selects.
#[derive(Debug, Default)]
struct Strips {
    headers: HashMap<String, Strip>,
    footers: HashMap<String, Strip>,
    header: Option<String>,
    footer: Option<String>,
}

impl Strips {
    /// Reads the tags in a node.
    fn collect(&mut self, document: &Document, node: usize) {
        for &child in document.children(node) {
            let name = attribute(document, child, "name");
            let strip = || Strip {
                source: document.clone(),
                element: child,
            };
            match document.name(child) {
                Some("htmlpageheader") => {
                    self.headers.insert(name, strip());
                }
                Some("htmlpagefooter") => {
                    self.footers.insert(name, strip());
                }
                Some("sethtmlpageheader") => {
                    self.header = Some(name);
                    self.collect(document, child);
                }
                Some("sethtmlpagefooter") => {
                    self.footer = Some(name);
                    self.collect(document, child);
                }
                _ => self.collect(document, child),
            }
        }
    }
}

/// The value of an attribute, or an empty text.
pub fn attribute(document: &Document, node: usize, name: &str) -> String {
    let attribute = document.attribute(node, name);
    let value = attribute.map_or(&[][..], Attribute::value);
    String::from_utf8_lossy(value).into_owned()
}

/// The first element with a name.
pub fn find(document: &Document, node: usize, name: &str) -> Option<usize> {
    document.children(node).iter().find_map(|&child| {
        if document.name(child) == Some(name) {
            return Some(child);
        }
        find(document, child, name)
    })
}

/// The tables in a node.
fn tables(document: &Document, node: usize, found: &mut Vec<usize>) {
    for &child in document.children(node) {
        if document.name(child) == Some("table") {
            found.push(child);
        } else {
            tables(document, child, found);
        }
    }
}

/// If an element is in a node.
fn contains(document: &Document, node: usize, element: usize) -> bool {
    let mut children = document.children(node).iter();
    children.any(|&child| child == element || contains(document, child, element))
}

/// Gives an id to each element in a node that has none.
fn name_elements(document: &mut Document, node: usize, names: &mut HashMap<String, usize>) {
    for child in document.children(node).to_vec() {
        if document.name(child).is_none() {
            continue;
        }
        let mut name = attribute(document, child, "id");
        if name.is_empty() {
            name = format!("element-{child}");
            let id = Attribute {
                name: "id".to_owned(),
                value: Some(name.clone().into_bytes()),
            };
            document.set_attribute(child, id);
        }
        names.insert(name, child);
        name_elements(document, child, names);
    }
}

/// The cells in a node.
fn cells(document: &Document, node: usize, found: &mut Vec<usize>) {
    for &child in document.children(node) {
        if matches!(document.name(child), Some("th" | "td")) {
            found.push(child);
        }
        cells(document, child, found);
    }
}

/// The comments for mPDF in a node.
fn comments(document: &Document, node: usize, found: &mut Vec<(usize, usize, String)>) {
    for &child in document.children(node) {
        if let Kind::Comment(text) = document.kind(child) {
            if let Some(text) = text.strip_prefix(MARKER) {
                let text = text.strip_suffix(MARKER).unwrap_or(text);
                found.push((node, child, text.to_owned()));
            }
        } else {
            comments(document, child, found);
        }
    }
}

impl Markup {
    /// Reads a document.
    ///
    /// # Errors
    ///
    /// There is no text.
    pub fn new(html: &str) -> Result<Self, LoadError> {
        let mut body = parse(html)?;
        let mut found = Vec::new();
        comments(&body, 0, &mut found);
        let mut strips = Strips::default();
        for (parent, comment, text) in found {
            strips.collect(&load_html(text.as_bytes())?, 0);
            body.remove_child(parent, comment);
        }
        let header = strips.header.and_then(|name| strips.headers.remove(&name));
        let footer = strips.footer.and_then(|name| strips.footers.remove(&name));
        Ok(Self {
            body,
            header,
            footer,
        })
    }

    /// The text of the `<title>`.
    pub fn title(&self) -> String {
        let title = find(&self.body, 0, "title");
        let texts = title.map(|title| self.body.children(title));
        let texts = texts.unwrap_or_default().iter();
        let texts = texts.filter_map(|&text| match self.body.kind(text) {
            Kind::Text(text) => Some(text.trim()),
            _ => None,
        });
        texts.collect()
    }

    /// The language of the document.
    pub fn language(&self) -> Option<String> {
        let html = self.body.document_element()?;
        let language = attribute(&self.body, html, "lang");
        (!language.is_empty()).then_some(language)
    }

    /// The tables that are not in another table.
    pub fn tables(&self) -> Vec<usize> {
        let mut found = Vec::new();
        tables(&self.body, 0, &mut found);
        found
    }

    /// The document with only one of its elements.
    pub fn only(&self, element: usize) -> Document {
        let (mut document, body) = self.empty();
        document.append(body, element);
        document
    }

    /// The cells of all tables, in the order of the document.
    pub fn cells(&self) -> Vec<usize> {
        let mut found = Vec::new();
        cells(&self.body, 0, &mut found);
        found
    }

    /// The document with an id for each element, and the elements by their ids.
    pub fn named(&self) -> (Document, HashMap<String, usize>) {
        let mut document = self.body.clone();
        let mut names = HashMap::new();
        name_elements(&mut document, 0, &mut names);
        (document, names)
    }

    /// The table around an element.
    pub fn table_of(&self, element: usize) -> Option<usize> {
        let mut tables = self.tables().into_iter();
        tables.find(|&table| contains(&self.body, table, element))
    }

    /// Puts declarations before the other styles of an element.
    pub fn add_style(&mut self, element: usize, declarations: &str) {
        let style = attribute(&self.body, element, "style");
        let style = Attribute {
            name: "style".to_owned(),
            value: Some(format!("{declarations}; {style}").into_bytes()),
        };
        self.body.set_attribute(element, style);
    }

    /// The document without its text, and its `<body>`.
    fn empty(&self) -> (Document, usize) {
        let mut document = self.body.clone();
        let body = find(&document, 0, "body").unwrap_or_default();
        for child in document.children(body).to_vec() {
            document.remove_child(body, child);
        }
        (document, body)
    }

    /// A document that has only a header or footer, one time on each page,
    /// with the styles of this document.
    pub fn repeated(&self, strip: &Strip, pages: usize) -> Document {
        let (mut document, body) = self.empty();
        for page in 1..=pages {
            let element = document.create(Kind::Element {
                name: "div".to_owned(),
                attributes: Vec::new(),
            });
            if page > 1 {
                document.set_attribute(
                    element,
                    Attribute {
                        name: "style".to_owned(),
                        value: Some(b"break-before: page".to_vec()),
                    },
                );
            }
            document.append(body, element);
            let numbers = Numbers { page, pages };
            for &child in strip.source.children(strip.element) {
                numbers.copy(&strip.source, child, &mut document, element);
            }
        }
        document
    }
}

/// The numbers in a header or footer.
struct Numbers {
    page: usize,
    pages: usize,
}

impl Numbers {
    /// Copies a node with all that it contains.
    fn copy(&self, source: &Document, node: usize, target: &mut Document, parent: usize) {
        let kind = match source.kind(node) {
            Kind::Text(text) => {
                let text = text.replace(PAGE, &self.page.to_string());
                Kind::Text(text.replace(PAGES, &self.pages.to_string()))
            }
            kind => kind.clone(),
        };
        let copy = target.create(kind);
        target.append(parent, copy);
        for &child in source.children(node) {
            self.copy(source, child, target, copy);
        }
    }
}
