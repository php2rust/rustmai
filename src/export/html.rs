//! `Reader\Html` of `PhpSpreadsheet` and `src/Export/Spreadsheet/Writer/XlsxWriter.php`:
//! the workbook of a report, from the table of its template.
//!
//! It reads what the templates of the reports have: the cells of one table
//! with bold text and line breaks.

use php2rs_compatibility_tools::dom_html::{Document, Kind, load_html};
use rust_xlsxwriter::{ColNum, Format, FormatAlign, Workbook, XlsxError};

use super::entity::{COLUMN_SPACE, SHEET_NAME, number_in, shown_number, width};

/// The text that an empty cell has in a template.
const NO_BREAK_SPACE: &str = "\u{a0}";

/// The width of a column without a text.
const EMPTY_WIDTH: f64 = 9.140_625;

/// A cell of the table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub is_bold: bool,
}

impl Cell {
    /// The value, if it is a number.
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        number_in(&self.text)
    }

    /// The cell has no text.
    fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The text has a line break.
    fn is_wrapped(&self) -> bool {
        self.text.contains('\n')
    }
}

/// The text of a node as `processDomElement()` reads it: each text without
/// the space around it.
fn read(document: &Document, node: usize, cell: &mut Cell) {
    for &child in document.children(node) {
        if let Kind::Text(text) = document.kind(child) {
            let words = text.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
            if words != NO_BREAK_SPACE {
                cell.text.push_str(&words);
            }
            continue;
        }
        match document.name(child).unwrap_or_default() {
            "br" => cell.text.push('\n'),
            name => {
                cell.is_bold |= matches!(name, "b" | "strong");
                read(document, child, cell);
            }
        }
    }
}

/// The `<tr>` elements in a node.
fn find_rows(document: &Document, node: usize, rows: &mut Vec<usize>) {
    for &child in document.children(node) {
        if document.name(child) == Some("tr") {
            rows.push(child);
        } else {
            find_rows(document, child, rows);
        }
    }
}

/// The rows of the table.
///
/// # Errors
///
/// The text is not HTML.
pub fn rows(html: &str) -> Result<Vec<Vec<Cell>>, String> {
    // `replaceNonAscii()`: the parser gets no other letters.
    let mut source = String::with_capacity(html.len());
    for letter in html.chars() {
        if letter.is_ascii() {
            source.push(letter);
        } else {
            source.push_str("&#");
            source.push_str(&u32::from(letter).to_string());
            source.push(';');
        }
    }
    let document = load_html(source.as_bytes()).map_err(|error| error.to_string())?;
    let root = document.document_element().ok_or("The text is empty")?;
    let mut rows = Vec::new();
    find_rows(&document, root, &mut rows);
    let cells = |row| {
        let cells = document.children(row).iter().copied();
        let cells = cells.filter(|&cell| matches!(document.name(cell), Some("td" | "th")));
        let cells = cells.map(|node| {
            let mut cell = Cell::default();
            read(&document, node, &mut cell);
            cell
        });
        cells.collect()
    };
    Ok(rows.into_iter().map(cells).collect())
}

/// The file.
///
/// # Errors
///
/// There are too many rows or columns.
pub fn file(rows: &[Vec<Cell>]) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name(SHEET_NAME)?;
    // The reader makes no cells without a text, so the sheet ends at the last
    // column with one.
    let last_text = |cells: &Vec<Cell>| cells.iter().rposition(|cell| !cell.is_empty());
    let columns = rows.iter().filter_map(last_text).max();
    let mut widths = vec![0.0_f64; columns.map_or(0, |last| last + 1)];
    for (index, cells) in (0..).zip(rows) {
        for (column, cell) in cells.iter().take(widths.len()).enumerate() {
            let number = ColNum::try_from(column).map_err(|_| XlsxError::RowColumnLimitError)?;
            let mut style = Format::new();
            if index > 0 {
                style = style
                    .set_align(FormatAlign::Top)
                    .set_align(FormatAlign::Left);
            }
            if cell.is_bold {
                style = style.set_bold();
            }
            if cell.is_wrapped() {
                style = style.set_text_wrap();
            }
            if cell.is_empty() {
                sheet.write_blank(index, number, &style)?;
                continue;
            }
            let shown = if let Some(value) = cell.number() {
                sheet.write_number_with_format(index, number, value, &style)?;
                shown_number(value)
            } else {
                sheet.write_string_with_format(index, number, &cell.text, &style)?;
                cell.text.clone()
            };
            widths[column] = widths[column].max(width(&shown, index == 0));
        }
    }
    for (column, width) in (0..).zip(&widths) {
        let width = if *width > 0.0 { *width } else { EMPTY_WIDTH };
        sheet.set_column_width(column, width - COLUMN_SPACE)?;
    }
    let last = ColNum::try_from(widths.len().max(1) - 1);
    let last = last.map_err(|_| XlsxError::RowColumnLimitError)?;
    sheet.autofilter(0, 0, 0, last)?;
    workbook.save_to_buffer()
}
