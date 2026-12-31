//! `src/Export/Base/XlsxRenderer.php` and
//! `src/Export/Package/SpoutSpreadsheet.php`: a workbook for spreadsheet
//! programs.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_float;
use rust_xlsxwriter::utility::column_number_to_name;
use rust_xlsxwriter::{
    ColNum, DocProperties, Format, FormatBorder, Formula, RowNum, Workbook, Worksheet, XlsxError,
};

use super::{Cell, Table};
use crate::constants;

/// The color of the titles.
pub(super) const TITLE_BACKGROUND: u32 = 0x00ee_eeee;
/// The size of the font, in points.
pub(super) const FONT_SIZE: u8 = 12;
const SECONDS_PER_DAY: i64 = 86_400;
/// The day of the Unix epoch, as the number of a day in a workbook.
const EPOCH: i64 = 25_569;

/// How a workbook shows the value of a cell.
const fn number_format(cell: &Cell) -> Option<&'static str> {
    match cell {
        Cell::Date(_) => Some("yyyy-mm-dd"),
        Cell::Duration {
            shows_seconds: false,
            ..
        } => Some("[hh]:mm"),
        Cell::Duration { .. } => Some("[hh]:mm:ss"),
        _ => None,
    }
}

/// The format of a cell that has the style of its row.
fn with_number_format(style: &Format, cell: &Cell) -> Format {
    match number_format(cell) {
        Some(format) => style.clone().set_num_format(format),
        None => style.clone(),
    }
}

/// Some seconds as days.
pub(super) fn days(seconds: i64) -> f64 {
    let number = |value| to_float(&Value::Int(value));
    number(seconds) / number(SECONDS_PER_DAY)
}

/// `DateHelper::toExcel($date)`: the local time as a number of days.
fn day_number(date: &DateTimeImmutable) -> f64 {
    let local = date.get_timestamp() + i64::from(date.get_offset());
    days(local + EPOCH * SECONDS_PER_DAY)
}

/// The number that a workbook stores for a cell, if it is a number.
fn number(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(number) => Some(*number),
        Cell::Date(date) => Some(day_number(date)),
        Cell::Duration { seconds, .. } => Some(days(*seconds)),
        Cell::Empty | Cell::Text(_) | Cell::Bool(_) => None,
    }
}

fn write_cell(
    sheet: &mut Worksheet,
    (row, column): (RowNum, ColNum),
    cell: &Cell,
    style: &Format,
) -> Result<(), XlsxError> {
    let format = with_number_format(style, cell);
    match cell {
        Cell::Text(text) => {
            // An XML parser reads each line end as a line feed.
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            sheet.write_string_with_format(row, column, text, &format)?
        }
        Cell::Bool(value) => sheet.write_boolean_with_format(row, column, *value, &format)?,
        _ => match number(cell) {
            Some(number) => sheet.write_number_with_format(row, column, number, &format)?,
            None => sheet,
        },
    };
    Ok(())
}

/// The last row, with the sums. `last` is the number of the row before it.
fn write_totals(
    sheet: &mut Worksheet,
    table: &Table,
    last: RowNum,
    style: &Format,
) -> Result<(), XlsxError> {
    // A row without a value is not written.
    if !table.columns.iter().any(super::columns::Column::has_total) {
        return Ok(());
    }
    let style = style.clone().set_bold().set_border_top(FormatBorder::Thin);
    for (index, column) in (0..).zip(&table.columns) {
        let cells = || {
            table
                .rows
                .iter()
                .filter_map(|row| row.get(usize::from(index)))
        };
        let format = cells().next().map(|cell| with_number_format(&style, cell));
        let format = format.as_ref().unwrap_or(&style);
        if !column.has_total() {
            sheet.write_blank(last, index, format)?;
            continue;
        }
        let name = column_number_to_name(index);
        let sum: f64 = cells().filter_map(number).sum();
        let formula = Formula::new(format!("=SUBTOTAL(9,{name}2:{name}{last})"));
        // Some programs show this result and do not calculate it again.
        let formula = formula.set_result(sum.to_string());
        sheet.write_formula_with_format(last, index, formula, format)?;
    }
    Ok(())
}

/// The file.
///
/// # Errors
///
/// A text is too long for a cell, or there are too many rows.
pub fn file(table: &Table) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    workbook.set_properties(&DocProperties::new().set_author(constants::SOFTWARE));
    let style = Format::new().set_font_size(FONT_SIZE).set_shrink();
    let title_style = style
        .clone()
        .set_bold()
        .set_background_color(TITLE_BACKGROUND)
        .set_border_bottom(FormatBorder::Thin);

    let sheet = workbook.add_worksheet();
    let mut last_column = 0;
    for ((index, column), title) in (0..).zip(&table.columns).zip(&table.titles) {
        sheet.set_column_width(index, column.width)?;
        sheet.write_string_with_format(0, index, title, &title_style)?;
        last_column = index;
    }
    sheet.autofilter(0, 0, 0, last_column)?;

    let mut next_row = 1;
    for cells in &table.rows {
        for (index, cell) in (0..).zip(cells) {
            write_cell(sheet, (next_row, index), cell, &style)?;
        }
        next_row += 1;
    }
    if !table.rows.is_empty() {
        write_totals(sheet, table, next_row, &style)?;
    }
    workbook.save_to_buffer()
}
