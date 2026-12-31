//! `Service/SupportWorkbook.php`: a workbook with a sheet for each customer
//! and a summary.

use std::collections::HashSet;

use kimai_rs::export::entity::{COLUMN_SPACE, Cell as ShownCell, width};
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use rust_xlsxwriter::{ColNum, Format, RowNum, Workbook, Worksheet, XlsxError};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::period::Period;
use crate::report::{Report, hours};

pub(crate) const CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// The longest name of a sheet.
const TITLE_LENGTH: usize = 31;
/// The column with the descriptions, which can be long.
const DESCRIPTION: ColNum = 3;
const DESCRIPTION_WIDTH: u8 = 60;

/// `trans($key)` in the language of the workbook.
pub(crate) fn translated(locale: &str, key: &str, values: &PhpArray) -> Result<String, Thrown> {
    let translator = RequestTranslator::new(locale.to_owned());
    let text = translator.trans(Some(key.as_bytes()), values, None, None)?;
    Ok(text.to_string_lossy().into_owned())
}

/// `getFilename($report, $locale)`.
pub(crate) fn file_name(period: &Period, locale: &str) -> Result<String, Thrown> {
    Ok(format!("support_hours_{}.xlsx", period.slug(locale)?))
}

/// The names of the sheets, in small letters.
struct Titles {
    used: HashSet<String>,
    /// The name for a customer without one.
    fallback: String,
}

impl Titles {
    /// `sheetTitle($name, $fallback, $used)`: a name that is permitted and not
    /// in use.
    fn add(&mut self, name: &str) -> String {
        let name = name.replace(['[', ']', ':', '*', '?', '/', '\\'], "-");
        let name = Some(name.trim_matches(['\'', ' '])).filter(|name| !name.is_empty());
        let name = name.unwrap_or(&self.fallback).to_owned();
        let start = |length: usize| name.chars().take(length).collect::<String>();
        let mut title = start(TITLE_LENGTH);
        // A program does not open a file with this name of a sheet.
        title.truncate(title.trim_end_matches('\'').len());
        let mut number = 2;
        while !self.used.insert(title.to_lowercase()) {
            let end = format!(" ({number})");
            title = start(TITLE_LENGTH - end.len()) + &end;
            number += 1;
        }
        title
    }
}

/// A sheet and the longest text of each column.
struct Sheet {
    cells: Worksheet,
    widths: Vec<f64>,
    row: RowNum,
}

enum Cell<'a> {
    Text(&'a str),
    Number(f64),
    Empty,
}

impl Sheet {
    fn new(title: &str, columns: usize) -> Result<Self, XlsxError> {
        let mut sheet = Worksheet::new();
        sheet.set_name(title)?;
        Ok(Self {
            cells: sheet,
            widths: vec![0.0; columns],
            row: 0,
        })
    }

    /// The titles are wrapped only in the column with the descriptions.
    fn write(&mut self, cells: &[Cell<'_>], is_bold: bool) -> Result<(), XlsxError> {
        for ((column, cell), widest) in (0..).zip(cells).zip(&mut self.widths) {
            let mut format = Format::new();
            if is_bold {
                format = format.set_bold();
            }
            if column == DESCRIPTION {
                format = format.set_text_wrap();
            }
            let shown = match cell {
                Cell::Text(text) => {
                    // An XML parser reads each line end as a line feed.
                    let text = text.replace("\r\n", "\n").replace('\r', "\n");
                    self.cells
                        .write_string_with_format(self.row, column, &text, &format)?;
                    text
                }
                Cell::Number(number) => {
                    self.cells
                        .write_number_with_format(self.row, column, *number, &format)?;
                    ShownCell::Number(*number).shown()
                }
                Cell::Empty => continue,
            };
            *widest = widest.max(width(&shown, false));
        }
        self.row += 1;
        Ok(())
    }

    /// `finish($sheet, …)`.
    fn finish(mut self) -> Result<Worksheet, XlsxError> {
        for (column, width) in (0..).zip(self.widths) {
            if column == DESCRIPTION {
                let format = Format::new().set_text_wrap();
                self.cells.set_column_format(column, &format)?;
                self.cells.set_column_width(column, DESCRIPTION_WIDTH)?;
            } else {
                self.cells.set_column_width(column, width - COLUMN_SPACE)?;
            }
        }
        Ok(self.cells)
    }
}

/// The original leaves a zero and an empty text out.
fn filled(cell: Cell<'_>) -> Cell<'_> {
    match cell {
        Cell::Text("") | Cell::Number(0.0) => Cell::Empty,
        cell => cell,
    }
}

/// `write($report, $locale)`: the file.
pub(crate) fn file(report: &Report, locale: &str) -> Result<Vec<u8>, Thrown> {
    let get = |key: &str| translated(locale, key, &PhpArray::new());
    let own = |key: &str| get(&format!("support_hours.workbook.{key}"));
    let texts = Texts {
        customer: get("customer")?,
        titles: [
            get("date")?,
            own("user_email")?,
            own("duration_hours")?,
            get("description")?,
        ],
        total: own("total")?,
        summary: own("summary")?,
        total_hours: own("total_hours")?,
        grand_total: own("grand_total")?,
    };
    write(report, &texts).map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))
}

struct Texts {
    customer: String,
    titles: [String; 4],
    total: String,
    summary: String,
    total_hours: String,
    grand_total: String,
}

fn write(report: &Report, texts: &Texts) -> Result<Vec<u8>, XlsxError> {
    let mut titles = Titles {
        used: HashSet::new(),
        fallback: texts.customer.clone(),
    };
    // First the summary, so that no customer can have its name.
    let summary = titles.add(&texts.summary);
    let mut workbook = Workbook::new();
    for customer in report.customers() {
        let mut sheet = Sheet::new(&titles.add(customer.name), texts.titles.len())?;
        sheet.write(
            &texts.titles.each_ref().map(|title| Cell::Text(title)),
            true,
        )?;
        for entry in &customer.entries {
            let day = entry.date.format("Y-m-d");
            let cells = [
                Cell::Text(&day),
                Cell::Text(entry.email.as_ref().unwrap_or(&entry.user)),
                Cell::Number(hours(entry.duration)),
                Cell::Text(&entry.description),
            ];
            sheet.write(&cells.map(filled), false)?;
        }
        let total = Cell::Number(hours(customer.duration));
        sheet.write(&[Cell::Text(&texts.total), Cell::Empty, total], true)?;
        workbook.push_worksheet(sheet.finish()?);
    }

    let mut sheet = Sheet::new(&summary, 2)?;
    let header = [&texts.customer, &texts.total_hours].map(|title| Cell::Text(title));
    sheet.write(&header, true)?;
    for customer in report.largest_customers() {
        let total = Cell::Number(hours(customer.duration));
        sheet.write(&[Cell::Text(customer.name), total].map(filled), false)?;
    }
    let total = Cell::Number(hours(report.duration()));
    sheet.write(&[Cell::Text(&texts.grand_total), total], true)?;
    workbook.push_worksheet(sheet.finish()?);
    workbook.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rstest::rstest;

    use super::Titles;

    /// Answers of the original.
    #[rstest]
    #[case::usual(&["Summary", "A"], "B", "B")]
    #[case::same(&["Summary"], "summary", "summary (2)")]
    #[case::third(&["A", "a (2)"], "A", "A (3)")]
    #[case::forbidden(&[], "'a/b\\c:d*e?[f]' ", "a-b-c-d-e--f-")]
    #[case::empty(&[], " '' ", "Customer")]
    #[case::long(&[], "0123456789012345678901234567890123", "0123456789012345678901234567890")]
    #[case::long_and_used(
        &["0123456789012345678901234567890"],
        "0123456789012345678901234567890123",
        "012345678901234567890123456 (2)"
    )]
    fn names_a_sheet(#[case] used: &[&str], #[case] name: &str, #[case] title: &str) {
        let mut titles = Titles {
            used: used
                .iter()
                .map(|title| title.to_lowercase())
                .collect::<HashSet<_>>(),
            fallback: "Customer".to_owned(),
        };
        assert_eq!(titles.add(name), title);
    }
}
