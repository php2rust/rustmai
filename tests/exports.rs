//! The cells and the names of exported files, with answers that Kimai gave
//! (`tests/recorded/record_exports.php`).

use kimai_rs::export::columns::columns;
use kimai_rs::export::{Cell, Table, Template, csv, filename, format};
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
    assert_eq!(expected, columns(&names, shows_rates).len());
}

#[test]
fn a_column_is_there_one_time() {
    let names = ["date", "unknown", "end", "date"].map(str::to_owned);
    let titles: Vec<_> = columns(&names, true)
        .iter()
        .map(|column| column.title)
        .collect();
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
