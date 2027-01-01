//! `src/Invoice/Renderer/DocxRenderer.php`: a Word document with the values
//! of an invoice in the place of names such as `${invoice.number}`.
//!
//! The original replaces text in the XML of the file. Here, the parts of the
//! document are read as XML, so a value cannot damage the file.

use std::borrow::Cow;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use quick_xml::escape::unescape;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use super::package::Package;
use super::picture::Picture;
use super::picture::word::Pictures;
use crate::doctrine::entity::text;

/// The part with the text of the document.
const MAIN_PART: &str = "word/document.xml";
/// The value of a line that marks the row of the table.
const ROW_MARKS: [&str; 2] = ["${entry.description}", "${entry.row}"];

pub(super) type Events = Vec<Event<'static>>;

/// An error of the file as an exception.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
pub(super) fn exception(error: impl ToString) -> Thrown {
    let message = format!("Invalid invoice document: {}", error.to_string());
    Thrown::new("Exception", message, 0)
}

/// `render($document, $model)`: the document with the values of the invoice
/// and of its lines.
///
/// # Errors
///
/// The file is no Word document.
pub fn render(
    document: &[u8],
    values: &PhpArray,
    lines: &[PhpArray],
    pictures: &[Picture],
) -> Result<Vec<u8>, Thrown> {
    let mut package = Package::open(document)?;
    for name in package.names()? {
        if !is_text_part(&name) {
            continue;
        }
        let Some(mut events) = package.part(&name)? else {
            continue;
        };
        join_names(&mut events);
        let mut pictures = Pictures::new(pictures);
        events = fill(pictures.fill(events), values);
        if name == MAIN_PART {
            events = repeat_row(events, lines);
        }
        package.set_part(&name, events)?;
        pictures.store(&mut package, &name)?;
    }
    package.finish()
}

/// The document, its headers and its footers.
fn is_text_part(name: &str) -> bool {
    let is_numbered = |start: &str| {
        let number = name.strip_prefix(start);
        let number = number.and_then(|name| name.strip_suffix(".xml"));
        number.is_some_and(|number| number.parse::<u32>().is_ok())
    };
    name == MAIN_PART || is_numbered("word/header") || is_numbered("word/footer")
}

pub(super) fn read(xml: &str) -> Result<Events, Thrown> {
    let mut reader = Reader::from_str(xml);
    let mut events = Vec::new();
    loop {
        match reader.read_event().map_err(exception)? {
            Event::Eof => return Ok(events),
            event => events.push(event.into_owned()),
        }
    }
}

pub(super) fn write(events: Events) -> Result<Vec<u8>, Thrown> {
    let mut writer = Writer::new(Vec::new());
    for event in events {
        writer.write_event(event).map_err(exception)?;
    }
    Ok(writer.into_inner())
}

/// If this is the begin of an element with this name.
pub(super) fn starts(event: &Event<'_>, name: &str) -> bool {
    matches!(event, Event::Start(start) if start.name().as_ref() == name)
}

/// If this is the end of an element with this name.
pub(super) fn ends(event: &Event<'_>, name: &str) -> bool {
    matches!(event, Event::End(end) if end.name().as_ref() == name)
}

/// The text of an event. A text that has its values already can have `&lt;`.
fn text_of(event: &Event<'_>) -> Option<String> {
    match event {
        Event::Text(text) => {
            let text = text.to_string();
            Some(unescape(&text).map_or_else(|_| text.clone(), Cow::into_owned))
        }
        _ => None,
    }
}

fn text_event(text: &str) -> Event<'static> {
    Event::Text(BytesText::new(text).into_owned())
}

/// `fixBrokenMacros()`: Word often divides a name into more than one text.
/// The first text gets the full name.
fn join_names(events: &mut Events) {
    let mut texts = Vec::new();
    let mut is_text = false;
    for index in 0..events.len() {
        let event = &events[index];
        if starts(event, "w:t") || ends(event, "w:t") {
            is_text = starts(event, "w:t");
        } else if ends(event, "w:p") {
            for (index, text) in joined(&std::mem::take(&mut texts)) {
                events[index] = text_event(&text);
            }
        } else if is_text && let Some(text) = text_of(event) {
            texts.push((index, text));
        }
    }
}

/// The texts of a paragraph in which each name is in one text. Only a text
/// that changes is in the result.
fn joined(texts: &[(usize, String)]) -> Vec<(usize, String)> {
    let mut changed: Vec<(usize, String)> = Vec::new();
    // The text that has the begin of a name without its end.
    let mut open: Option<(usize, String)> = None;
    for (index, text) in texts {
        let Some((first, begin)) = open.take() else {
            if has_open_name(text) {
                open = Some((*index, text.clone()));
            }
            continue;
        };
        let Some(end) = text.find('}') else {
            // A second `$` begins another name.
            if text.contains('$') {
                open = has_open_name(text).then(|| (*index, text.clone()));
            } else {
                changed.push((*index, String::new()));
                open = Some((first, begin + text));
            }
            continue;
        };
        let (name, rest) = text.split_at(end + 1);
        let begin = begin + name;
        changed.push((first, begin));
        changed.push((*index, rest.to_owned()));
        if has_open_name(rest) {
            open = Some((*index, rest.to_owned()));
        }
    }
    changed
}

/// If the text ends in a name that is not complete.
fn has_open_name(text: &str) -> bool {
    text.rfind('$').is_some_and(|start| {
        let name = &text[start + 1..];
        !name.contains('}') && (name.is_empty() || name.starts_with('{'))
    })
}

/// The first and the last event of the row with this event.
fn row_around(events: &[Event<'_>], place: usize) -> Option<(usize, usize)> {
    let mut depth = 0_usize;
    let start = events[..place].iter().rposition(|event| {
        if ends(event, "w:tr") {
            depth += 1;
        }
        let is_start = starts(event, "w:tr");
        if is_start && depth > 0 {
            depth -= 1;
            return false;
        }
        is_start
    })?;
    Some((start, end_of_row(events, start)?))
}

/// The end of the row that begins here.
fn end_of_row(events: &[Event<'_>], start: usize) -> Option<usize> {
    let mut depth = 0_usize;
    let rest = events[start..].iter().position(|event| {
        if starts(event, "w:tr") {
            depth += 1;
        }
        if ends(event, "w:tr") {
            depth -= 1;
        }
        depth == 0
    })?;
    Some(start + rest)
}

/// What a row does with a cell that is as high as more than one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Merge {
    Begins,
    Continues,
}

/// If a row has the begin or a next part of such a cell.
fn has_merge(row: &[Event<'_>], merge: Merge) -> bool {
    row.iter().any(|event| {
        let (Event::Empty(element) | Event::Start(element)) = event else {
            return false;
        };
        if element.name().as_ref() != "w:vMerge" {
            return false;
        }
        let value = element.try_get_attribute("w:val").ok().flatten();
        let begins = value.is_some_and(|value| value.value.as_ref() == "restart");
        begins == (merge == Merge::Begins)
    })
}

/// `cloneRow()`: the row with the mark, one time for each line of the invoice.
fn repeat_row(events: Events, lines: &[PhpArray]) -> Events {
    let texts: Vec<_> = events.iter().map(text_of).collect();
    let place = ROW_MARKS.iter().find_map(|mark| {
        let has_mark =
            |text: &Option<String>| text.as_ref().is_some_and(|text| text.contains(mark));
        texts.iter().position(has_mark)
    });
    // A document can have only the sums.
    let Some((start, mut end)) = place.and_then(|place| row_around(&events, place)) else {
        return events;
    };
    if has_merge(&events[start..=end], Merge::Begins) {
        while let Some(next) = events[end + 1..]
            .iter()
            .position(|event| !matches!(event, Event::Text(_)))
            .map(|skipped| end + 1 + skipped)
            .filter(|next| starts(&events[*next], "w:tr"))
            .and_then(|next| end_of_row(&events, next))
            .filter(|next| has_merge(&events[end + 1..=*next], Merge::Continues))
        {
            end = next;
        }
    }
    let mut result = events[..start].to_vec();
    for (number, line) in (1..).zip(lines) {
        let row = events[start..=end]
            .iter()
            .map(|event| numbered(event, number))
            .collect();
        let values = line.iter().filter_map(|(name, value)| {
            let Key::Str(name) = name else { return None };
            let name = String::from_utf8_lossy(name.as_bytes());
            Some((format!("{name}#{number}"), value.clone()))
        });
        result.extend(fill(row, &values.collect()));
    }
    result.extend_from_slice(&events[end + 1..]);
    result
}

/// `indexClonedVariables()`: the names in the text with the number of the row,
/// before an option such as `:100x50`. A name without a value shows it.
fn numbered<'a>(event: &Event<'a>, number: usize) -> Event<'a> {
    let Some(text) = text_of(event).filter(|text| text.contains("${")) else {
        return event.clone();
    };
    let number = number.to_string();
    let mut result = String::new();
    let mut rest = text.as_str();
    while let Some((before, name)) = rest.split_once("${") {
        let Some((name, after)) = name.split_once('}') else {
            break;
        };
        let (name, option) = name.split_at(name.find(':').unwrap_or(name.len()));
        for part in [before, "${", name, "#", &number, option, "}"] {
            result.push_str(part);
        }
        rest = after;
    }
    result.push_str(rest);
    text_event(&result)
}

/// `setValue()`: puts the values in the place of their names. A line end
/// becomes a break of Word.
fn fill(events: Events, values: &PhpArray) -> Events {
    let mut result = Vec::with_capacity(events.len());
    for event in events {
        let filled = text_of(&event).and_then(|text| replaced(&text, values));
        let Some(filled) = filled else {
            result.push(event);
            continue;
        };
        let filled = filled.replace("\r\n", "\n").replace('\r', "\n");
        for (number, line) in filled.split('\n').enumerate() {
            if number > 0 {
                let mut start = BytesStart::new("w:t");
                start.push_attribute(("xml:space", "preserve"));
                result.push(Event::End(BytesEnd::new("w:t")));
                result.push(Event::Empty(BytesStart::new("w:br")));
                result.push(Event::Start(start));
            }
            result.push(text_event(line));
        }
    }
    result
}

/// The text with the values; `None` if it has no name of a value. A name that
/// is not known stays as it is.
pub(super) fn replaced(text: &str, values: &PhpArray) -> Option<String> {
    let mut result = String::new();
    let mut rest = text;
    let mut is_changed = false;
    while let Some(start) = rest.find("${") {
        let (before, name) = rest.split_at(start);
        result.push_str(before);
        let Some(end) = name.find('}') else {
            rest = name;
            break;
        };
        if let Some(value) = value(values, &name[2..end]) {
            result.push_str(&value);
            is_changed = true;
        } else {
            result.push_str(&name[..=end]);
        }
        rest = &name[end + 1..];
    }
    result.push_str(rest);
    is_changed.then_some(result)
}

/// The text of a value. A list, such as that of the taxes, has none.
pub(super) fn value(values: &PhpArray, name: &str) -> Option<String> {
    let value = values.get(&Key::from(name))?;
    if matches!(value, Value::Array(_)) {
        return None;
    }
    Some(text(value).unwrap_or_default())
}
