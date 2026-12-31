//! The cells and the names of exported files, with answers that Kimai gave
//! (`tests/recorded/record_exports.php`).

use kimai_rs::export::columns::columns;
use kimai_rs::export::entity::{
    self, ACTIVITY_COLUMNS, CUSTOMER_COLUMNS, Column, Kind, PROJECT_COLUMNS, USER_COLUMNS,
};
use kimai_rs::export::{Cell, Table, Template, csv, filename, format, html, project_report};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::Value;
use rstest::rstest;
use serde_json::{Value as Json, json};

use crate::EXPORTS;

/// Gives each recorded entry to `answer`, which makes the same entry again.
#[track_caller]
fn assert_recorded(name: &str, answer: impl Fn(&Json) -> Json) {
    let recorded = EXPORTS[name].as_array().unwrap();
    let actual: Vec<Json> = recorded.iter().map(answer).collect();
    assert_eq!(*recorded, actual);
}

#[test]
fn names_of_files() {
    assert_recorded("names", |entry| {
        json!([
            entry[0],
            filename::ascii(entry[0].as_str().unwrap()).unwrap()
        ])
    });
}

#[test]
fn texts_that_can_be_formulas() {
    assert_recorded("texts", |entry| {
        json!([entry[0], format::harmless_text(entry[0].as_str().unwrap())])
    });
}

#[test]
fn texts_that_are_too_long() {
    assert_recorded("long_texts", |entry| {
        let count = usize::try_from(entry[1].as_u64().unwrap()).unwrap();
        let text = format::harmless_text(&entry[0].as_str().unwrap().repeat(count));
        let start: String = text.chars().take(4).collect();
        json!([entry[0], entry[1], text.chars().count(), start])
    });
}

#[test]
fn durations() {
    assert_recorded("durations", |entry| {
        let seconds = entry[0].as_i64().unwrap();
        json!([
            seconds,
            format::duration(seconds, false),
            format::duration(seconds, true),
            format::hours(seconds),
        ])
    });
}

#[test]
fn rates() {
    assert_recorded("rates", |entry| {
        json!([entry[0], format::two_decimals(entry[0].as_f64().unwrap())])
    });
}

#[rstest]
#[case::comma(",")]
#[case::semicolon(";")]
fn cells_of_a_csv_file(#[case] separator: &str) {
    let text = |text: &str| Cell::Text(text.to_owned());
    let table = Table {
        columns: Vec::new(),
        titles: vec!["title".to_owned()],
        rows: vec![vec![
            Cell::Empty,
            text("a b"),
            text("x,y"),
            text("x;y"),
            text("say \"yes\""),
            text("two\r\nlines"),
            text("back\\\"slash"),
            text(""),
            text("0"),
            Cell::Number(1.5),
            Cell::Number(0.0),
            Cell::Number(1_234_567.89),
            Cell::Number(100.0),
            Cell::Bool(true),
            Cell::Bool(false),
        ]],
    };
    let file = String::from_utf8(csv::file(&table, separator.as_bytes()[0])).unwrap();
    let recorded = EXPORTS["csv"][separator].as_str().unwrap();
    assert_eq!(format!("title\n{recorded}"), file);
}

#[rstest]
#[case::with_rates(true, 25)]
#[case::without_rates(false, 20)]
fn number_of_default_columns(#[case] shows_rates: bool, #[case] expected: usize) {
    let names = Template::default().columns;
    assert_eq!(expected, columns(&names, shows_rates).unwrap().len());
}

#[test]
fn a_column_is_there_one_time() {
    let names = ["date", "unknown", "end", "date"].map(str::to_owned);
    let columns = columns(&names, true).unwrap();
    let titles: Vec<_> = columns.iter().map(|column| &*column.title).collect();
    assert_eq!(vec!["date", "end"], titles);
}

#[test]
fn a_file_needs_a_column() {
    let error = Table::new(Vec::new(), &[], |title| Ok(title.to_owned())).unwrap_err();
    assert_eq!(
        "At least one column is required",
        error.message.to_string_lossy()
    );
}

/// The type and the value of a cell, and the width of its column as a title
/// and as a value.
#[test]
fn cells_and_widths_of_a_workbook_of_entities() {
    assert_recorded("entity_cells", |entry| {
        let text = entry[0].as_str().unwrap();
        let cell = entity::Cell::new(Kind::Text, Some(&text.into()));
        let shown = cell.shown();
        let width = |is_title| (!shown.is_empty()).then(|| entity::width(&shown, is_title));
        let widths = [width(true), width(false)];
        let (kind, value) = match cell {
            // PHP has some of these numbers as integers.
            entity::Cell::Number(number) if entry[2].as_f64() == Some(number) => {
                ("n", entry[2].clone())
            }
            entity::Cell::Number(number) => ("n", json!(number)),
            _ => ("s", json!(shown)),
        };
        json!([text, kind, value, widths[0], widths[1]])
    });
}

#[rstest]
#[case::customers("customer_columns", &CUSTOMER_COLUMNS)]
#[case::projects("project_columns", &PROJECT_COLUMNS)]
#[case::activities("activity_columns", &ACTIVITY_COLUMNS)]
#[case::users("user_columns", &USER_COLUMNS)]
fn columns_of_entities(#[case] name: &str, #[case] columns: &[Column]) {
    let columns: Vec<Json> = columns
        .iter()
        .map(|column| {
            let kind = match (column.kind, column.property) {
                (Kind::Text, _) => "string",
                (Kind::Boolean, _) => "boolean",
                (Kind::Duration, _) => "duration",
                (Kind::Date, _) => "date",
                (Kind::DateTime, _) => "datetime",
                (Kind::List, _) => "array",
                (Kind::Number, "id") => "integer",
                (Kind::Number, _) => "float",
            };
            json!([column.label, kind, column.permissions, "messages"])
        })
        .collect();
    assert_eq!(EXPORTS[name], json!(columns));
}

/// The number of a day is that of the place where the date is.
#[test]
fn dates_in_a_workbook_of_entities() {
    assert_recorded("dates", |entry| {
        let date = DateTimeImmutable::new(entry[0].as_str().unwrap(), None).unwrap();
        match entity::Cell::new(Kind::Date, Some(&DateTime::object(date))) {
            entity::Cell::Date { days, shown, .. } => json!([entry[0], days, shown]),
            cell => panic!("{cell:?} is not a date"),
        }
    });
}

#[rstest]
#[case::hidden(None, entity::Cell::Empty)]
#[case::no_value(Some(Value::Null), entity::Cell::Duration(0))]
#[case::a_value(Some(Value::Int(360_060)), entity::Cell::Duration(360_060))]
fn a_duration_in_a_workbook_of_entities(
    #[case] value: Option<Value>,
    #[case] expected: entity::Cell,
) {
    assert_eq!(expected, entity::Cell::new(Kind::Duration, value.as_ref()));
}

#[test]
fn tables_of_reports() {
    assert_recorded("reports", |entry| {
        let rows = html::rows(entry[0].as_str().unwrap()).unwrap();
        let value = |cell: &html::Cell| match cell.number() {
            _ if cell.text.is_empty() => Json::Null,
            Some(number) => json!(number),
            None => json!(cell.text),
        };
        let row = |cells: &Vec<html::Cell>| {
            let cells = cells.iter().map(|cell| json!([value(cell), cell.is_bold]));
            cells.collect::<Vec<_>>()
        };
        json!([entry[0], rows.iter().map(row).collect::<Vec<_>>()])
    });
}

#[test]
fn formats_of_amounts() {
    assert_recorded("money_formats", |entry| {
        json!([entry[0], project_report::money_format(entry[0].as_str())])
    });
}
