//! The CSS property `text-transform`, which mPDF applies and `fulgur` does
//! not know: the texts of the document get the other letters.

use php2rs_compatibility_tools::dom_html::{Document, Kind, save_html};
use twig_cssinliner_extra::CssInlinerExtension;

use super::markup::{Markup, attribute, parse};

/// The name of the property.
pub const PROPERTY: &str = "text-transform";

/// The blocks of `mpdf/src/Tag`. In a cell, mPDF ignores their styles.
const BLOCKS: [&str; 31] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "ul",
];

/// A value of the property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Letters {
    Unchanged,
    Upper,
    Lower,
    Capitals,
}

impl Letters {
    /// The value in a `style` attribute.
    fn of(style: &str) -> Option<Self> {
        let declarations = style.split(';').filter_map(|part| part.split_once(':'));
        let mut values =
            declarations.filter(|(name, _)| name.trim().eq_ignore_ascii_case(PROPERTY));
        let (_, value) = values.next_back()?;
        let value = value.split('!').next().unwrap_or_default().trim();
        match value.to_ascii_lowercase().as_str() {
            "uppercase" => Some(Self::Upper),
            "lowercase" => Some(Self::Lower),
            "capitalize" => Some(Self::Capitals),
            "none" => Some(Self::Unchanged),
            _ => None,
        }
    }

    fn apply(self, text: &str) -> String {
        match self {
            Self::Unchanged => text.to_owned(),
            Self::Upper => text.to_uppercase(),
            Self::Lower => text.to_lowercase(),
            Self::Capitals => capitals(text),
        }
    }
}

/// The first letter of each word as a capital.
fn capitals(text: &str) -> String {
    let mut is_start = true;
    let mut changed = String::with_capacity(text.len());
    for letter in text.chars() {
        if is_start {
            changed.extend(letter.to_uppercase());
        } else {
            changed.push(letter);
        }
        is_start = letter.is_whitespace();
    }
    changed
}

/// The ids of the elements with the property.
fn styles(document: &Document, node: usize, is_in_cell: bool, found: &mut Vec<(String, Letters)>) {
    for &child in document.children(node) {
        let name = document.name(child).unwrap_or_default();
        if !is_in_cell || !BLOCKS.contains(&name) {
            let letters = Letters::of(&attribute(document, child, "style"));
            found.extend(letters.map(|letters| (attribute(document, child, "id"), letters)));
        }
        let is_in_cell = is_in_cell || matches!(name, "td" | "th");
        styles(document, child, is_in_cell, found);
    }
}

/// Changes the texts in a node.
fn change(document: &mut Document, node: usize, letters: Letters, styled: &[(usize, Letters)]) {
    let own = styled.iter().find(|(element, _)| *element == node);
    let letters = own.map_or(letters, |(_, letters)| *letters);
    let children = document.children(node).to_vec();
    let is_text = |child: &usize| matches!(document.kind(*child), Kind::Text(_));
    if letters != Letters::Unchanged && children.iter().any(is_text) {
        // A text has no other way to change than a new node in its place.
        for &child in &children {
            document.remove_child(node, child);
        }
        for &child in &children {
            let next = match document.kind(child) {
                Kind::Text(text) => {
                    let text = letters.apply(text);
                    document.create(Kind::Text(text))
                }
                _ => child,
            };
            document.append(node, next);
        }
    }
    for child in document.children(node).to_vec() {
        if !matches!(document.name(child), None | Some("style" | "title")) {
            change(document, child, letters, styled);
        }
    }
}

/// Applies the property to the texts of the pages.
///
/// A style that the program cannot read changes nothing.
pub fn transform(markup: &mut Markup) {
    let (document, names) = markup.named();
    let Ok(source) = save_html(&document, false) else {
        return;
    };
    let Ok(source) = CssInlinerExtension::inline_css(&source, &[]) else {
        return;
    };
    let Ok(document) = parse(&String::from_utf8_lossy(&source)) else {
        return;
    };
    let mut found = Vec::new();
    styles(&document, 0, false, &mut found);
    let styled: Vec<_> = found
        .into_iter()
        .filter_map(|(id, letters)| Some((*names.get(&id)?, letters)))
        .collect();
    change(&mut markup.body, 0, Letters::Unchanged, &styled);
}
