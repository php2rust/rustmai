//! `src/Export/Base/CsvRenderer.php`: a file with comma-separated values.

use php2rs_compatibility_tools::value::Value;
use symfony_translation::php::csv::fputcsv;

use super::format::duration;
use super::{Cell, Table};

/// The text of a cell.
fn text(cell: &Cell) -> Vec<u8> {
    match cell {
        Cell::Empty => Vec::new(),
        Cell::Text(text) => text.clone().into_bytes(),
        Cell::Number(number) => {
            let text = Value::Float(*number).to_php_string();
            text.unwrap_or_default().as_bytes().to_vec()
        }
        Cell::Bool(value) => vec![if *value { b'1' } else { b'0' }],
        Cell::Date(date) => date.format("Y-m-d").into_bytes(),
        Cell::Duration {
            seconds,
            shows_seconds,
        } => duration(*seconds, *shows_seconds).into_bytes(),
    }
}

/// The file. It has no row with sums.
pub fn file(table: &Table, separator: u8) -> Vec<u8> {
    let titles = table.titles.iter().map(|title| title.clone().into_bytes());
    let mut file = fputcsv(&titles.collect::<Vec<_>>(), separator, b'"', b"\n");
    for row in &table.rows {
        let cells: Vec<_> = row.iter().map(text).collect();
        file.extend(fputcsv(&cells, separator, b'"', b"\n"));
    }
    file
}
