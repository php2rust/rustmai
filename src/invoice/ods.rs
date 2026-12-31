//! `src/Invoice/Renderer/OdsRenderer.php`: an `OpenDocument` workbook with the
//! values of an invoice in the place of names such as `${invoice.number}`.
//!
//! The original reads the file with `PhpSpreadsheet` and writes a new one. Here,
//! only the changed cells are new, so the file keeps everything else.

use std::iter;
use std::ops::Range;

use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use super::docx::{Events, ends, exception, replaced, starts};
use super::package::Package;
use super::picture::{Picture, named, open_document};
use super::xlsx::{
    LINE_MARK, NO_TEMPLATE_ROW, SEARCHED_COLUMNS, SEARCHED_ROWS, has_formula_value, number,
    sheet_name,
};

const CONTENT: &str = "content.xml";
const SETTINGS: &str = "settings.xml";
const TABLE: &str = "table:table";
const ROW: &str = "table:table-row";
const CELL: &str = "table:table-cell";
const COVERED_CELL: &str = "table:covered-table-cell";
const FORMULA: &str = "table:formula";
const PARAGRAPH: &str = "text:p";
/// The attributes with addresses of cells, without the brackets of a formula.
const ADDRESSES: [&str; 5] = [
    "table:print-ranges",
    "table:cell-range-address",
    "table:base-cell-address",
    "table:target-range-address",
    "calcext:target-range-address",
];
/// The attributes with the kind and the value of a cell.
const VALUES: [&str; 2] = ["office:", "calcext:value-type"];

/// `render($document, $model)`: the workbook with the values of the invoice
/// and of its lines. `title` becomes the name of the sheet.
///
/// # Errors
///
/// The file is no `OpenDocument` workbook, or it has no row for the lines.
pub fn render(
    document: &[u8],
    title: &str,
    values: &PhpArray,
    lines: &[PhpArray],
    pictures: &[Picture],
) -> Result<Vec<u8>, Thrown> {
    let mut package = Package::open(document)?;
    let mut settings = package.part(SETTINGS)?.unwrap_or_default();
    let active = active_table(&settings);
    let missing = || exception("content.xml is missing");
    let content = package.part(CONTENT)?.ok_or_else(missing)?;
    let mut sheet = Sheet::find(content, active.as_deref())?;
    if lines.len() > 1 {
        sheet.add_rows(lines.len())?;
    }
    sheet.add_pictures(pictures)?;
    sheet.fill(values, lines)?;
    let name = sheet_name(title);
    if !name.is_empty() {
        rename_in_settings(&mut settings, &sheet.name, &name);
        sheet.rename(&name)?;
    }

    open_document::store(&sheet.events, pictures, &mut package)?;
    package.set_part(CONTENT, sheet.events)?;
    if !settings.is_empty() {
        package.set_part(SETTINGS, settings)?;
    }
    package.finish()
}

/// The element that an event begins, also one without a content.
fn element<'a>(event: &'a Event<'static>) -> Option<&'a BytesStart<'static>> {
    match event {
        Event::Start(element) | Event::Empty(element) => Some(element),
        _ => None,
    }
}

fn is_element(event: &Event<'static>, name: &str) -> bool {
    element(event).is_some_and(|element| element.name().as_ref() == name)
}

/// The value of an attribute.
fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    let attribute = element.try_get_attribute(name).ok().flatten()?;
    unescaped(&attribute)
}

fn unescaped(attribute: &Attribute<'_>) -> Option<String> {
    let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}

/// How often a row or a cell is there.
fn repeats(element: &BytesStart<'_>, name: &str) -> u32 {
    let count = attribute(element, name).and_then(|count| count.parse().ok());
    count.unwrap_or(1)
}

/// The element with other values of its attributes. An attribute without a
/// value is not in the result.
fn with_attributes(
    element: &BytesStart<'_>,
    change: impl Fn(&str, String) -> Option<String>,
) -> Result<BytesStart<'static>, Thrown> {
    let name = element.name().as_ref().to_owned();
    let mut result = BytesStart::new(name);
    for attribute in element.attributes() {
        let attribute = attribute.map_err(exception)?;
        let key = attribute.key.as_ref();
        let value = unescaped(&attribute).unwrap_or_default();
        if let Some(value) = change(key, value) {
            result.push_attribute((key, value.as_str()));
        }
    }
    Ok(result)
}

/// The same kind of event with other values of its attributes.
fn changed(
    event: &Event<'static>,
    change: impl Fn(&str, String) -> Option<String>,
) -> Result<Event<'static>, Thrown> {
    Ok(match event {
        Event::Start(element) => Event::Start(with_attributes(element, change)?),
        Event::Empty(element) => Event::Empty(with_attributes(element, change)?),
        event => event.clone(),
    })
}

/// The place after the end of the element that begins here.
fn end_of(events: &[Event<'static>], start: usize) -> usize {
    let Some(Event::Start(element)) = events.get(start) else {
        return start + 1;
    };
    let name = element.name();
    let name = name.as_ref();
    let mut depth = 0_usize;
    let rest = events[start..].iter().position(|event| {
        if starts(event, name) {
            depth += 1;
        } else if ends(event, name) {
            depth -= 1;
        }
        depth == 0
    });
    rest.map_or(events.len(), |rest| start + rest + 1)
}

/// The elements of these names that are not in each other.
fn elements(events: &[Event<'static>], names: &[&str]) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut place = 0;
    while place < events.len() {
        if names.iter().any(|name| is_element(&events[place], name)) {
            let end = end_of(events, place);
            result.push(place..end);
            place = end;
        } else {
            place += 1;
        }
    }
    result
}

/// If an item of the settings has the name of the active sheet.
fn is_active_item(event: &Event<'static>) -> bool {
    starts(event, "config:config-item")
        && element(event)
            .and_then(|element| attribute(element, "config:name"))
            .is_some_and(|name| name == "ActiveTable")
}

/// The name of the sheet that a program shows first.
fn active_table(settings: &[Event<'static>]) -> Option<String> {
    let item = settings.iter().position(is_active_item)?;
    let text = text_of(&settings[item + 1..end_of(settings, item)]);
    Some(text).filter(|name| !name.is_empty())
}

/// Puts the new name of a sheet in the settings of the views.
fn rename_in_settings(settings: &mut Events, old: &str, new: &str) {
    if let Some(item) = settings.iter().position(is_active_item) {
        let content = item + 1..end_of(settings, item).saturating_sub(1);
        if content.start <= content.end && text_of(&settings[content.clone()]) == old {
            let name = Event::Text(BytesText::new(new).into_owned());
            settings.splice(content, [name]);
        }
    }
    for event in settings {
        if !is_element(event, "config:config-item-map-entry") {
            continue;
        }
        let renamed = changed(event, |_, value| {
            Some(if value == old { new.to_owned() } else { value })
        });
        if let Ok(renamed) = renamed {
            *event = renamed;
        }
    }
}

/// The text of a part of the document. The note of a cell is not in it.
fn text_of(events: &[Event<'static>]) -> String {
    let mut text = String::new();
    let mut place = 0;
    while let Some(event) = events.get(place) {
        if is_element(event, "office:annotation") {
            place = end_of(events, place);
            continue;
        }
        match event {
            Event::Text(part) => text.push_str(part),
            Event::GeneralRef(name) => {
                if let Some(letter) = name.resolve_char_ref().ok().flatten() {
                    text.push(letter);
                } else if let Some(letters) = resolve_predefined_entity(name) {
                    text.push_str(letters);
                }
            }
            Event::Start(element) | Event::Empty(element) => match element.name().as_ref() {
                "text:s" => {
                    let count = repeats(element, "text:c");
                    text.extend(iter::repeat_n(' ', count as usize));
                }
                "text:tab" => text.push('\t'),
                "text:line-break" => text.push('\n'),
                _ => {}
            },
            _ => {}
        }
        place += 1;
    }
    text
}

/// The text of a cell, with one line for each paragraph.
fn cell_text(cell: &[Event<'static>]) -> String {
    let paragraphs = paragraphs(cell);
    let lines = paragraphs
        .into_iter()
        .map(|place| text_of(&cell[place]))
        .collect::<Vec<_>>();
    lines.join("\n")
}

/// The paragraphs of a cell, but not those of a note.
fn paragraphs(cell: &[Event<'static>]) -> Vec<Range<usize>> {
    let parts = elements(cell, &["office:annotation", PARAGRAPH]);
    let is_paragraph = |part: &Range<usize>| is_element(&cell[part.start], PARAGRAPH);
    parts.into_iter().filter(is_paragraph).collect()
}

/// The paragraphs for a text. The format joins spaces, except for its own
/// elements.
fn paragraphs_of(text: &str) -> Events {
    let mut events = Vec::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        events.push(Event::Start(BytesStart::new(PARAGRAPH)));
        let mut part = String::new();
        let flush = |part: &mut String, events: &mut Events| {
            if !part.is_empty() {
                events.push(Event::Text(BytesText::new(part).into_owned()));
                part.clear();
            }
        };
        let mut was_space = true;
        for letter in line.chars() {
            if letter == '\t' {
                flush(&mut part, &mut events);
                events.push(Event::Empty(BytesStart::new("text:tab")));
            } else if letter == ' ' && was_space {
                flush(&mut part, &mut events);
                events.push(Event::Empty(BytesStart::new("text:s")));
            } else {
                part.push(letter);
            }
            was_space = letter == ' ';
        }
        flush(&mut part, &mut events);
        events.push(Event::End(BytesEnd::new(PARAGRAPH)));
    }
    events
}

/// The cells of a row with the number of their columns.
fn cells(row: &[Event<'static>]) -> Vec<(u32, Range<usize>)> {
    let mut column = 1;
    let mut result = Vec::new();
    for place in elements(row, &[CELL, COVERED_CELL]) {
        let cell = element(&row[place.start]);
        let count = cell.map_or(1, |cell| repeats(cell, "table:number-columns-repeated"));
        result.push((column, place));
        column += count;
    }
    result
}

/// If a cell has a name of a value of a line.
fn has_line_mark(cell: &[Event<'static>]) -> bool {
    let formula = cell.first().and_then(element);
    let formula = formula.and_then(|cell| attribute(cell, FORMULA));
    let text = formula.unwrap_or_else(|| cell_text(cell));
    text.to_lowercase().contains(LINE_MARK)
}

/// A cell with its value in the place of the names.
fn filled_cell(
    cell: &[Event<'static>],
    values: &PhpArray,
    lines: &[PhpArray],
    line: usize,
) -> Result<Events, Thrown> {
    let Some(start) = cell.first().and_then(element) else {
        return Ok(cell.to_vec());
    };
    let formula = attribute(start, FORMULA);
    let used = if has_line_mark(cell) {
        lines.get(line)
    } else {
        Some(values)
    };
    let text = formula.clone().unwrap_or_else(|| cell_text(cell));
    let filled = used.and_then(|used| replaced(&text, used));
    let is_value = |key: &str| VALUES.iter().any(|name| key.starts_with(name));
    let others = |keep: &dyn Fn(&str) -> bool| {
        with_attributes(start, |key, value| {
            (keep(key) && !is_value(key)).then_some(value)
        })
    };
    let Some(filled) = filled else {
        // The program that opens the file calculates the formula.
        return if formula.is_some() {
            Ok(vec![
                Event::Start(others(&|_| true)?),
                Event::End(start.to_end().into_owned()),
            ])
        } else {
            Ok(cell.to_vec())
        };
    };
    let is_text = used.is_some_and(|used| has_formula_value(&text, used));
    if formula.is_some() && !is_text {
        let start = others(&|key| key != FORMULA)?;
        let end = start.to_end().into_owned();
        let mut start = start.clone();
        start.push_attribute((FORMULA, filled.as_str()));
        return Ok(vec![Event::Start(start), Event::End(end)]);
    }
    let mut result = others(&|key| key != FORMULA)?;
    // The value of a user must not become a formula.
    if let Some(number) = number(&filled).filter(|_| !is_text) {
        result.push_attribute(("office:value-type", "float"));
        result.push_attribute(("office:value", number.to_string().as_str()));
    } else {
        result.push_attribute(("office:value-type", "string"));
    }
    let end = result.to_end().into_owned();
    let mut events = vec![Event::Start(result)];
    events.extend(paragraphs_of(&filled));
    // A note or a picture stays.
    let texts = paragraphs(cell);
    let content = 1..cell.len().saturating_sub(1);
    let rest = content.filter(|place| texts.iter().all(|text| !text.contains(place)));
    events.extend(rest.map(|place| cell[place].clone()));
    events.push(Event::End(end));
    Ok(events)
}

/// The content of the workbook with the sheet for the invoice.
struct Sheet {
    events: Events,
    /// The events of the sheet.
    place: Range<usize>,
    name: String,
}

impl Sheet {
    /// The sheet with this name, or the first one.
    fn find(events: Events, name: Option<&str>) -> Result<Self, Thrown> {
        let tables = elements(&events, &[TABLE]);
        let name_of = |place: &Range<usize>| {
            let table = element(&events[place.start]);
            table.and_then(|table| attribute(table, "table:name"))
        };
        let active = tables
            .iter()
            .find(|place| name_of(place).as_deref() == name);
        let place = active.or_else(|| tables.first()).cloned();
        let place = place.ok_or_else(|| exception("There is no sheet."))?;
        let name = name_of(&place).unwrap_or_default();
        Ok(Self {
            events,
            place,
            name,
        })
    }

    /// The rows with their numbers.
    fn rows(&self) -> Vec<(u32, Range<usize>)> {
        let mut number = 1;
        let mut rows = Vec::new();
        for row in elements(&self.events[self.place.clone()], &[ROW]) {
            let row = self.place.start + row.start..self.place.start + row.end;
            let count = element(&self.events[row.start]);
            let count = count.map_or(1, |row| repeats(row, "table:number-rows-repeated"));
            rows.push((number, row));
            number += count;
        }
        rows
    }

    /// Changes a part of the sheet.
    fn splice(&mut self, place: Range<usize>, events: Events) {
        self.place.end = self.place.end - place.len() + events.len();
        self.events.splice(place, events);
    }

    /// `addTemplateRows()`: the row for the lines, one time for each of them.
    fn add_rows(&mut self, count: usize) -> Result<(), Thrown> {
        let rows = self.rows();
        let row = rows.into_iter().find(|(number, row)| {
            let row = &self.events[row.clone()];
            *number <= SEARCHED_ROWS
                && cells(row)
                    .into_iter()
                    .any(|(column, cell)| column <= SEARCHED_COLUMNS && has_line_mark(&row[cell]))
        });
        let (first, row) = row.ok_or_else(|| exception(NO_TEMPLATE_ROW))?;
        let added = u32::try_from(count - 1).map_err(exception)?;
        self.move_addresses(&Move::Down { first, added })?;
        let events = self.events[row.clone()].to_vec();
        let copies = iter::repeat_n(events, count).flatten().collect();
        self.splice(row, copies);
        Ok(())
    }

    /// The pictures in the cells with their names, which have no text then.
    fn add_pictures(&mut self, pictures: &[Picture]) -> Result<(), Thrown> {
        if pictures.is_empty() {
            return Ok(());
        }
        let cells = elements(&self.events[self.place.clone()], &[CELL]);
        for cell in cells.into_iter().rev() {
            let cell = self.place.start + cell.start..self.place.start + cell.end;
            let events = &self.events[cell.clone()];
            let Some(picture) = named(&cell_text(events), pictures) else {
                continue;
            };
            let Some(first) = element(&events[0]) else {
                continue;
            };
            let is_kept =
                |key: &str| key != FORMULA && VALUES.iter().all(|name| !key.starts_with(name));
            let first = with_attributes(first, |key, value| is_kept(key).then_some(value))?;
            let end = first.to_end().into_owned();
            let mut events = vec![Event::Start(first)];
            events.extend(open_document::frame(picture, pictures));
            events.push(Event::End(end));
            self.splice(cell, events);
        }
        Ok(())
    }

    /// Puts the values in the place of their names. Each row with a name of a
    /// line gets the values of the next line.
    fn fill(&mut self, values: &PhpArray, lines: &[PhpArray]) -> Result<(), Thrown> {
        let mut line = 0;
        let mut result = Vec::new();
        let mut last = self.place.start;
        for (_, place) in self.rows() {
            result.extend_from_slice(&self.events[last..place.start]);
            last = place.end;
            let row = &self.events[place];
            let mut end = 0;
            let mut is_line = false;
            for (_, cell) in cells(row) {
                result.extend_from_slice(&row[end..cell.start]);
                end = cell.end;
                let cell = &row[cell];
                is_line |= has_line_mark(cell);
                result.extend(filled_cell(cell, values, lines, line)?);
            }
            result.extend_from_slice(&row[end..]);
            if is_line && line + 1 < lines.len() {
                line += 1;
            }
        }
        result.extend_from_slice(&self.events[last..self.place.end]);
        self.splice(self.place.clone(), result);
        Ok(())
    }

    /// `setTitle()`: gives the sheet another name, also in the formulas.
    fn rename(&mut self, name: &str) -> Result<(), Thrown> {
        self.move_addresses(&Move::Rename(name))?;
        let start = self.place.start;
        self.events[start] = changed(&self.events[start], |key, value| {
            Some(if key == "table:name" {
                name.to_owned()
            } else {
                value
            })
        })?;
        name.clone_into(&mut self.name);
        Ok(())
    }

    /// Changes the addresses of the cells of this sheet in all formulas.
    fn move_addresses(&mut self, change: &Move<'_>) -> Result<(), Thrown> {
        for place in 0..self.events.len() {
            let event = &self.events[place];
            let is_here = self.place.contains(&place);
            let has_address = element(event).is_some_and(|element| {
                let mut names = ADDRESSES.iter().chain([&FORMULA]);
                names.any(|name| attribute(element, name).is_some())
            });
            if !has_address {
                continue;
            }
            self.events[place] = changed(event, |key, value| {
                Some(if key == FORMULA {
                    moved_formula(&value, &self.name, is_here, change)
                } else if ADDRESSES.contains(&key) {
                    let parts = split(&value, ' ');
                    let parts = parts
                        .into_iter()
                        .map(|part| moved_address(part, &self.name, is_here, change));
                    parts.collect::<Vec<_>>().join(" ")
                } else {
                    value
                })
            })?;
        }
        Ok(())
    }
}

/// How the addresses of a sheet change.
enum Move<'a> {
    /// There are new rows after the row `first`.
    Down {
        first: u32,
        added: u32,
    },
    Rename(&'a str),
}

/// The parts of a text between a separator that is not in the quoted name of a
/// sheet.
fn split(text: &str, separator: char) -> Vec<&str> {
    let mut is_quoted = false;
    let parts = text.split(|letter| {
        is_quoted ^= letter == '\'';
        letter == separator && !is_quoted
    });
    parts.collect()
}

/// A formula in which the addresses in brackets are changed. A text in the
/// formula stays as it is.
fn moved_formula(formula: &str, sheet: &str, is_here: bool, change: &Move<'_>) -> String {
    let mut result = String::new();
    for (number, part) in formula.split('"').enumerate() {
        if number > 0 {
            result.push('"');
        }
        if number % 2 == 1 {
            result.push_str(part);
            continue;
        }
        let mut rest = part;
        while let Some((before, after)) = rest.split_once('[') {
            let address = split(after, ']')[0];
            result.push_str(before);
            result.push('[');
            result.push_str(&moved_address(address, sheet, is_here, change));
            rest = &after[address.len()..];
        }
        result.push_str(rest);
    }
    result
}

/// An address such as `.A1`, `$'My sheet'.$A$1` or `.A1:.B2`. The second cell
/// is in the sheet of the first one if it names no other.
fn moved_address(address: &str, sheet: &str, is_here: bool, change: &Move<'_>) -> String {
    let mut is_moved = is_here;
    let cells = split(address, ':').into_iter().map(|part| {
        let Some((name, cell)) = part.rsplit_once('.') else {
            return part.to_owned();
        };
        if !name.is_empty() {
            let plain = name.trim_start_matches('$');
            let quoted = plain.strip_prefix('\'');
            let quoted = quoted.and_then(|name| name.strip_suffix('\''));
            is_moved = quoted.map_or_else(
                || plain == sheet,
                |quoted| quoted.replace("''", "'") == sheet,
            );
        }
        if !is_moved {
            return part.to_owned();
        }
        match change {
            Move::Rename(_) if name.is_empty() => part.to_owned(),
            Move::Rename(new) => {
                let absolute = if name.starts_with('$') { "$" } else { "" };
                format!("{absolute}'{}'.{cell}", new.replace('\'', "''"))
            }
            Move::Down { first, added } => {
                let column = cell.trim_end_matches(|letter: char| letter.is_ascii_digit());
                match cell[column.len()..].parse::<u32>() {
                    Ok(row) if row > *first => format!("{name}.{column}{}", row + added),
                    _ => part.to_owned(),
                }
            }
        }
    });
    cells.collect::<Vec<_>>().join(":")
}
