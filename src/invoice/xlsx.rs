//! `src/Invoice/Renderer/XlsxRenderer.php`,
//! `src/Invoice/Renderer/AbstractSpreadsheetRenderer.php` and
//! `src/Invoice/Renderer/AdvancedValueBinder.php`: a workbook with the values
//! of an invoice in the place of names such as `${invoice.number}`.

use std::io::Cursor;

use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use umya_spreadsheet::structs::drawing::spreadsheet::MarkerType;
use umya_spreadsheet::{Cell, Column, Image, Style, Worksheet};

use super::docx::{replaced, value};
use super::picture::{Picture, named};

/// The begin of the name of a value of a line.
pub(super) const LINE_MARK: &str = "${entry.";
/// Where the row for the lines must be: the original looks in this part.
pub(super) const SEARCHED_ROWS: u32 = 101;
pub(super) const SEARCHED_COLUMNS: u32 = 11;
/// The most characters in the name of a sheet.
const TITLE_LENGTH: usize = 31;
/// `Worksheet::getInvalidCharacters()`.
const INVALID_IN_TITLE: [char; 7] = ['*', ':', '/', '\\', '?', '[', ']'];
/// The error for a document without a name of a value of a line.
pub(super) const NO_TEMPLATE_ROW: &str = "Invalid invoice document, no template row found.";
/// A value with such a begin could become a formula.
const FORMULA_STARTS: [char; 6] = ['=', '-', '+', '@', '\t', '\r'];

/// An error of the file as an exception.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn exception(error: impl ToString) -> Thrown {
    Thrown::new("Exception", error.to_string(), 0)
}

/// `render($document, $model)`: the workbook with the values of the invoice
/// and of its lines. `title` becomes the name of the sheet.
///
/// # Errors
///
/// The file is no workbook, or it has no row for the lines.
pub fn render(
    document: &[u8],
    title: &str,
    values: &PhpArray,
    lines: &[PhpArray],
    pictures: &[Picture],
) -> Result<Vec<u8>, Thrown> {
    let source = Cursor::new(document);
    let book = umya_spreadsheet::reader::xlsx::read_reader(source, true);
    let mut book = book.map_err(exception)?;
    let sheet = book.active_sheet_mut();
    if lines.len() > 1 {
        add_rows(sheet, lines.len())?;
    }
    // A name of a value cannot be in a picture, so these are first.
    add_pictures(sheet, pictures);
    fill(sheet, values, lines);
    // The library stores a width for each column with a cell. Then a program
    // does not use its own default width.
    sheet.column_dimensions_mut().retain(|column| {
        let has_width = (column.width() - Column::default().width()).abs() > f64::EPSILON;
        has_width || column.hidden() || column.style() != &Style::default()
    });
    let name = sheet_name(title);
    if !name.is_empty() {
        sheet.set_name(name);
    }
    let mut target = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut target).map_err(exception)?;
    Ok(target)
}

/// The title of a template as the name of a sheet.
pub(super) fn sheet_name(title: &str) -> String {
    let end = title.floor_char_boundary(TITLE_LENGTH);
    title[..end].replace(INVALID_IN_TITLE, " ")
}

/// `getValue()`: the text of a cell; a formula has `=` as its begin.
fn text_of(cell: &Cell) -> String {
    if cell.is_formula() {
        return format!("={}", cell.formula());
    }
    cell.value().into_owned()
}

/// `addTemplateRows()`: the row for the lines, one time for each of them.
fn add_rows(sheet: &mut Worksheet, count: usize) -> Result<(), Thrown> {
    let (columns, rows) = sheet.highest_column_and_row();
    let has_mark = |row: u32| {
        (1..=columns.min(SEARCHED_COLUMNS)).any(|column| {
            let cell = sheet.cell((column, row));
            cell.is_some_and(|cell| text_of(cell).to_lowercase().contains(LINE_MARK))
        })
    };
    let first = (1..=rows.min(SEARCHED_ROWS)).find(|row| has_mark(*row));
    let missing = || exception(NO_TEMPLATE_ROW);
    let first = first.ok_or_else(missing)?;
    let added = u32::try_from(count - 1).map_err(exception)?;
    sheet.insert_new_row(first + 1, added);
    let height = sheet.row_dimension(first).filter(|row| row.custom_height());
    let height = height.map(umya_spreadsheet::Row::height);
    for row in first + 1..=first + added {
        for column in 1..=columns {
            let Some(cell) = sheet.cell((column, first)) else {
                continue;
            };
            let (text, style) = (text_of(cell), cell.style().clone());
            let copy = sheet.cell_mut((column, row));
            copy.set_style(style);
            if !text.is_empty() {
                bind(copy, &text);
            }
        }
        if let Some(height) = height {
            sheet.row_dimension_mut(row).set_height(height);
        }
    }
    Ok(())
}

/// `embedPng()`: the pictures in the cells with their names, which are empty
/// then.
fn add_pictures(sheet: &mut Worksheet, pictures: &[Picture]) {
    if pictures.is_empty() {
        return;
    }
    let (columns, rows) = sheet.highest_column_and_row();
    for (row, column) in (1..=rows).flat_map(|row| (1..=columns).map(move |column| (row, column))) {
        let cell = sheet.cell((column, row));
        let Some(picture) = cell.and_then(|cell| named(&text_of(cell), pictures)) else {
            continue;
        };
        let mut marker = MarkerType::default();
        marker.set_col(column - 1).set_row(row - 1);
        let mut image = Image::default();
        let (size, name) = (picture.pixels, format!("{}.png", picture.name));
        image.new_image_with_dimensions(size, size, &name, &*picture.content, marker);
        sheet.add_image(image);
        sheet.cell_mut((column, row)).set_blank();
    }
}

/// Puts the values in the place of their names. Each row with a name of a
/// line gets the values of the next line.
fn fill(sheet: &mut Worksheet, values: &PhpArray, lines: &[PhpArray]) {
    let (columns, rows) = sheet.highest_column_and_row();
    let default_height = sheet.sheet_format_properties().default_row_height();
    let mut line = 0;
    for row in 1..=rows {
        let mut is_line = false;
        for column in 1..=columns {
            let Some(cell) = sheet.cell((column, row)) else {
                continue;
            };
            let text = text_of(cell);
            let used = if text.to_lowercase().contains(LINE_MARK) {
                is_line |= line < lines.len();
                lines.get(line)
            } else {
                Some(values)
            };
            let Some(used) = used else {
                continue;
            };
            let Some(filled) = replaced(&text, used) else {
                continue;
            };
            let cell = sheet.cell_mut((column, row));
            if has_formula_value(&text, used) {
                // The value of a user must not become a formula.
                cell.set_value_string(filled);
                continue;
            }
            bind(cell, &filled);
            let breaks = filled.matches('\n').count();
            if breaks > 0 && !cell.is_formula() {
                cell.style_mut().alignment_mut().set_wrap_text(true);
                let dimension = sheet.row_dimension_mut(row);
                if dimension.custom_height() {
                    let lines = u32::try_from(breaks + 1).unwrap_or(u32::MAX);
                    dimension.set_height(default_height * f64::from(lines));
                }
            }
        }
        if is_line && line + 1 < lines.len() {
            line += 1;
        }
    }
}

/// If a value in the text begins as a formula.
pub(super) fn has_formula_value(text: &str, values: &PhpArray) -> bool {
    let names = text
        .split("${")
        .skip(1)
        .filter_map(|rest| rest.split_once('}'));
    names
        .filter_map(|(name, _)| value(values, name))
        .any(|value| value.starts_with(FORMULA_STARTS))
}

/// `DefaultValueBinder::bindValue()`: a formula, a number or a text.
fn bind(cell: &mut Cell, text: &str) {
    if let Some(formula) = text.strip_prefix('=').filter(|rest| !rest.is_empty()) {
        cell.set_formula(formula);
    } else if let Some(number) = number(text) {
        cell.set_value_number(number);
    } else {
        cell.set_value_string(text);
    }
}

/// The number that a text is for a spreadsheet. A text with a zero as its
/// begin, such as a postal code, is no number.
pub(super) fn number(text: &str) -> Option<f64> {
    let digits = text.trim_start_matches(['+', '-']);
    let is_code = digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.");
    let has_only_digits = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
    if is_code || !has_only_digits {
        return None;
    }
    text.parse().ok().filter(|number: &f64| number.is_finite())
}
