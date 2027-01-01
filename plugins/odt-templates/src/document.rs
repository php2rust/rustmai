//! `Odt/OdtDocument.php` and `Odt/TemplateData.php`: a text document with
//! values in the place of names such as `${entry.date}`.

use kimai_rs::invoice::package::Package;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use crate::xml::{Element, Node};

/// `OdtDocument::EXTENSION`.
pub(crate) const EXTENSION: &str = "odt";
/// `OdtDocument::CONTENT_TYPE`.
pub(crate) const CONTENT_TYPE: &str = "application/vnd.oasis.opendocument.text";

/// The start of the names that have a value for each record.
const RECORD_PREFIX: &str = "entry.";
/// The files with text: the body, and the headers and the footers.
const PARTS: [&str; 2] = ["content.xml", "styles.xml"];

/// `isTextDocument()`.
pub(crate) fn is_text_document(document: &[u8]) -> bool {
    let read = || -> Result<bool, Thrown> {
        let mut package = Package::open(document)?;
        let kind = package.text("mimetype")?;
        Ok(kind.as_deref() == Some(CONTENT_TYPE) && package.text(PARTS[0])?.is_some())
    };
    read().unwrap_or(false)
}

/// `render($data)`: the document with the values and one part for each row.
pub(crate) fn render(
    document: &[u8],
    values: &PhpArray,
    rows: &[PhpArray],
) -> Result<Vec<u8>, Thrown> {
    let mut package = Package::open(document)?;
    for part in PARTS {
        if let Some(xml) = package.text(part)? {
            let mut root = Element::read(&xml)?;
            root.for_each(&mut |element| {
                if element.is_paragraph() {
                    join_names(element);
                }
            });
            repeat_parts(&mut root, values, rows);
            fill(&mut root, &|name| value_of(values, name));
            package.set(part, root.write()?);
        }
    }
    package.finish()
}

/// The places of the names in a text: `/\$\{([^{}\s]+)\}/`.
fn names(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    while let Some(place) = text[start..].find("${") {
        let begin = start + place;
        let rest = &text[begin + 2..];
        let is_end = |letter: char| "{}".contains(letter) || matches!(letter, '\t'..='\r' | ' ');
        let length = rest.find(is_end).unwrap_or(rest.len());
        if length > 0 && rest[length..].starts_with('}') {
            start = begin + length + 3;
            found.push(begin..start);
        } else {
            start = begin + 2;
        }
    }
    found
}

/// `joinInParagraph($paragraph)`: a program can divide a name into more than
/// one text. The first of them gets the full name.
fn join_names(paragraph: &mut Element) {
    let mut texts = Vec::new();
    paragraph.own_texts(&mut texts);
    let mut starts = Vec::new();
    let mut all = String::new();
    for text in &texts {
        starts.push(all.len());
        all.push_str(text);
    }
    let text_at = |place: usize| starts.partition_point(|start| *start <= place) - 1;
    // The last name is first, so the places of the others stay the same.
    for name in names(&all).into_iter().rev() {
        let (first, last) = (text_at(name.start), text_at(name.end - 1));
        if first == last {
            continue;
        }
        texts[first].truncate(name.start - starts[first]);
        texts[first].push_str(&all[name.clone()]);
        for text in &mut texts[first + 1..last] {
            text.clear();
        }
        texts[last].drain(..name.end - starts[last]);
    }
}

/// If this is the part of the document for one record: the row of a table, or
/// else the item of a list, or else the paragraph.
fn is_record_part(element: &Element) -> bool {
    let is_container =
        |element: &Element| element.is("table:table-row") || element.is("text:list-item");
    if is_container(element) {
        return has_record_name(element, &is_container);
    }
    let is_other = |element: &Element| is_container(element) || element.is_paragraph();
    element.is_paragraph() && has_record_name(element, &is_other)
}

/// If the element has the name of a value of a record. The search does not go
/// into other parts.
fn has_record_name(element: &Element, is_part: &impl Fn(&Element) -> bool) -> bool {
    element.children.iter().any(|child| match child {
        Node::Text(text) => text.contains("${entry."),
        Node::Element(element) => !is_part(element) && has_record_name(element, is_part),
        Node::Other(_) => false,
    })
}

/// `repeatRecordParts()`: one copy of each part for each record.
fn repeat_parts(parent: &mut Element, values: &PhpArray, rows: &[PhpArray]) {
    let children = std::mem::take(&mut parent.children);
    for mut child in children {
        let Node::Element(element) = &mut child else {
            parent.children.push(child);
            continue;
        };
        if !is_record_part(element) {
            repeat_parts(element, values, rows);
            parent.children.push(child);
            continue;
        }
        for row in rows {
            let mut copy = element.clone();
            // Not all records have the same values.
            let missing = |name: &str| name.starts_with(RECORD_PREFIX).then(String::new);
            fill(&mut copy, &|name| {
                let is_known = row.contains_key(&Key::from(name));
                let known = value_of(if is_known { row } else { values }, name);
                let is_list = is_known || values.contains_key(&Key::from(name));
                known.or_else(|| missing(name).filter(|_| !is_list))
            });
            parent.children.push(Node::Element(copy));
        }
    }
}

/// The text of a value. It is `None` for a name that is not known and for a
/// list, so the name stays in the document.
fn value_of(values: &PhpArray, name: &str) -> Option<String> {
    let value = values.get(&Key::from(name))?;
    if matches!(value, Value::Array(_) | Value::Object(_)) {
        return None;
    }
    let text = value.to_php_string().unwrap_or_default();
    // XML does not permit the other control characters.
    let is_permitted =
        |letter: &char| matches!(letter, '\t' | '\n' | '\r') || !letter.is_ascii_control();
    Some(
        text.to_string_lossy()
            .chars()
            .filter(is_permitted)
            .collect(),
    )
}

/// `replaceIn($root, $values)`: puts the values in all texts of an element.
fn fill(element: &mut Element, value: &impl Fn(&str) -> Option<String>) {
    let children = std::mem::take(&mut element.children);
    for mut child in children {
        if let Node::Element(element) = &mut child {
            fill(element, value);
        }
        let Node::Text(text) = &child else {
            element.children.push(child);
            continue;
        };
        let mut filled = String::new();
        let mut end = 0;
        for name in names(text) {
            filled.push_str(&text[end..name.start]);
            let known = value(&text[name.start + 2..name.end - 1]);
            filled.push_str(known.as_deref().unwrap_or_else(|| &text[name.clone()]));
            end = name.end;
        }
        filled.push_str(&text[end..]);
        if filled == *text {
            element.children.push(child);
        } else {
            add_text(&mut element.children, &filled);
        }
    }
}

/// `setText($node, $text)`: an element for each tab and each end of a line.
fn add_text(nodes: &mut Vec<Node>, text: &str) {
    let text = text.replace("\r\n", "\n");
    for part in text.split_inclusive(['\n', '\r', '\t']) {
        let words = part.trim_end_matches(['\n', '\r', '\t']);
        if !words.is_empty() {
            nodes.push(Node::Text(words.to_owned()));
        }
        match part.chars().next_back() {
            Some('\t') => nodes.push(Node::empty("text:tab")),
            Some('\n' | '\r') => nodes.push(Node::empty("text:line-break")),
            _ => {}
        }
    }
}
