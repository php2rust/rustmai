//! The lines of invoices, the texts with Markdown and the documents, with
//! answers that Kimai gave (`tests/recorded/record_invoices.php`).

use std::io::{Cursor, Read, Write};
use std::sync::LazyLock;

use kimai_rs::doctrine::Database;
use kimai_rs::doctrine::entity::write;
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, USER};
use kimai_rs::invoice::document::DocumentName;
use kimai_rs::invoice::entry::Entry;
use kimai_rs::invoice::item::Item;
use kimai_rs::invoice::{calculator, docx, ods, xlsx};
use kimai_rs::markdown;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use rstest::rstest;
use serde_json::{Value as Json, json};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::DATABASE_URL;

static INVOICES: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/invoices.json")).unwrap());

/// An entity with an id and a name; the second one has a text for invoices.
fn entity(class: &str, id: &Json, name: &str) -> Object {
    let entity = construct(class, &[]).unwrap();
    let id = id.as_i64().unwrap();
    write(&entity, "id", id.into()).unwrap();
    if class != USER {
        write(&entity, "name", format!("{name} {id}").into()).unwrap();
        if id == 2 {
            let text = format!("Text of the {}", name.to_lowercase());
            write(&entity, "invoiceText", text.into()).unwrap();
        }
    }
    entity
}

/// The time record of an entry.
fn record(entry: &Json) -> Entry {
    let time = |name: &str| DateTimeImmutable::new(entry[name].as_str().unwrap(), None).unwrap();
    let record = Timesheet::new(&entity(USER, &entry["user"], "")).unwrap();
    let project = entity(PROJECT, &entry["project"], "Project");
    let activity = entity(ACTIVITY, &entry["activity"], "Activity");
    record.set_project(&project).unwrap();
    record.set_activity(&activity).unwrap();
    record.set_begin(&time("begin")).unwrap();
    record.set_end(Some(&time("end"))).unwrap();
    let duration = record.calculated_duration().unwrap();
    record.set_duration(duration).unwrap();
    record.set_rate(entry["rate"].as_f64().unwrap()).unwrap();
    record
        .set_internal_rate(entry["internal"].as_f64())
        .unwrap();
    record.set_hourly_rate(entry["hourly"].as_f64()).unwrap();
    record.set_fixed_rate(entry["fixed"].as_f64()).unwrap();
    record
        .set_description(entry["description"].as_str())
        .unwrap();
    Entry::of_record(record).unwrap()
}

fn line(item: &Item) -> Json {
    let time = |time: &Option<DateTimeImmutable>| time.as_ref().map(|time| time.format("c"));
    json!({
        "amount": item.amount,
        "rate": item.rate,
        "internal": item.internal_rate,
        "fixed": item.fixed_rate,
        "hourly": item.hourly_rate,
        "duration": item.duration,
        "description": item.description,
        "begin": time(&item.begin),
        "end": time(&item.end),
        "type": item.kind,
        "category": item.category,
    })
}

#[rstest]
fn lines_of_an_invoice(
    #[values(
        "default",
        "short",
        "user",
        "activity",
        "activity_user",
        "project",
        "project_user",
        "project_activity",
        "date",
        "date_user",
        "price",
        "weekly"
    )]
    calculator: &str,
    #[values("none", "one", "many", "end_of_a_year")] records: &str,
) {
    // The connection declares the entities.
    let _database = Database::new(DATABASE_URL).unwrap();
    let entries = INVOICES["records"][records].as_array().unwrap().iter();
    let entries: Vec<_> = entries.map(record).collect();
    let lines = calculator::find(calculator)
        .unwrap()
        .lines(&entries)
        .unwrap();
    let actual: Vec<_> = lines.iter().map(line).collect();
    let recorded = &INVOICES["calculators"][calculator][records];
    assert_eq!(*recorded, Json::from(actual));
}

/// The number of line ends after a block of code is not visible.
fn without_last_line_end(html: &str) -> String {
    html.replace("\n</code>", "</code>")
}

#[rstest]
#[case::words("words")]
#[case::line_break("line_break")]
#[case::list("list")]
#[case::numbers("numbers")]
#[case::table("table")]
#[case::link("link")]
#[case::link_with_a_title("link_with_a_title")]
#[case::address("address")]
#[case::image("image")]
#[case::image_without_a_text("image_without_a_text")]
#[case::html("html")]
#[case::html_in_a_line("html_in_a_line")]
#[case::heading("heading")]
#[case::equal_headings("equal_headings")]
#[case::number_of_a_task("number_of_a_task")]
#[case::fence("fence")]
#[case::quote("quote")]
fn texts_with_markdown(#[case] name: &str) {
    let recorded = &INVOICES["markdown"][name];
    let text = recorded["text"].as_str().unwrap();
    let full = recorded["full"].as_str();
    let actual = json!({
        "text": text,
        "html": without_last_line_end(&markdown::without_headings(text)),
        "full": full.map(|_| without_last_line_end(&markdown::full(text))),
    });
    assert_eq!(*recorded, actual);
}

#[test]
fn script_in_a_link() {
    let html = markdown::full("[text](javascript:alert(1))");
    assert_eq!("<p><a href=\"\">text</a></p>", html);
}

#[rstest]
#[case::word("Invoice-1_a.docx", Some("invoice-1_a.docx"))]
#[case::table("Table.xlsx", Some("table.xlsx"))]
#[case::open_table("Table.ods", Some("table.ods"))]
#[case::longest("averyveryverylongnam.docx", Some("averyveryverylongnam.docx"))]
#[case::too_long("averyveryverylongname1.docx", None)]
#[case::space("a b.docx", None)]
#[case::dot("a.b.docx", None)]
#[case::directory("../a.docx", None)]
#[case::template("a.html.twig", None)]
#[case::no_name(".docx", None)]
fn names_of_documents(#[case] name: &str, #[case] stored: Option<&str>) {
    let name = DocumentName::parse(name).and_then(|name| name.stored());
    assert_eq!(stored, name.as_deref());
}

/// The part of a Word document with the text.
const WORD_PART: &str = "word/document.xml";
/// The part of an `OpenDocument` workbook with its sheets.
const OPEN_PART: &str = "content.xml";

/// The text part of a Word document after its names have their values.
fn filled(body: &str, values: &PhpArray, lines: &[PhpArray]) -> String {
    let mut document = ZipWriter::new(Cursor::new(Vec::new()));
    document
        .start_file(WORD_PART, SimpleFileOptions::default())
        .unwrap();
    document.write_all(body.as_bytes()).unwrap();
    let document = document.finish().unwrap().into_inner();
    let document = docx::render(&document, values, lines, &[]).unwrap();
    let mut document = ZipArchive::new(Cursor::new(document)).unwrap();
    let mut text = String::new();
    let mut part = document.by_name(WORD_PART).unwrap();
    part.read_to_string(&mut text).unwrap();
    text
}

#[rstest]
#[case::name("<w:p><w:t>a ${x} b</w:t></w:p>", "<w:p><w:t>a 1 &lt; 2 b</w:t></w:p>")]
#[case::name_in_parts(
    "<w:p><w:t>$</w:t><w:t>{</w:t><w:t>x} b</w:t></w:p>",
    "<w:p><w:t>1 &lt; 2</w:t><w:t></w:t><w:t> b</w:t></w:p>"
)]
#[case::unknown_name("<w:p><w:t>${z}</w:t></w:p>", "<w:p><w:t>${z}</w:t></w:p>")]
#[case::line_end(
    "<w:p><w:t>${y}</w:t></w:p>",
    "<w:p><w:t>a</w:t><w:br/><w:t xml:space=\"preserve\">b</w:t></w:p>"
)]
#[case::row(
    "<w:tr><w:p><w:t>${entry.description}</w:t></w:p></w:tr>",
    "<w:tr><w:p><w:t>One</w:t></w:p></w:tr><w:tr><w:p><w:t>Two</w:t></w:p></w:tr>"
)]
// PhpWord numbers the names of a row, so a name without a value shows its number.
#[case::names_in_a_row(
    "<w:tr><w:p><w:t>${entry.row}${x}${z}${z:5}</w:t></w:p></w:tr>",
    "<w:tr><w:p><w:t>${entry.row#1}1 &lt; 2${z#1}${z#1:5}</w:t></w:p></w:tr>\
     <w:tr><w:p><w:t>${entry.row#2}1 &lt; 2${z#2}${z#2:5}</w:t></w:p></w:tr>"
)]
fn word_document(#[case] body: &str, #[case] expected: &str) {
    let values = php_array!["x" => "1 < 2", "y" => "a\nb"];
    let lines = ["One", "Two"].map(|text| php_array!["entry.description" => text]);
    assert_eq!(expected, filled(body, &values, &lines));
}

/// The cells of the first column of a table with two lines.
#[rstest]
#[case::text("One", "One")]
#[case::formula("=1+1", "=1+1")]
#[case::command("@SUM(1)", "@SUM(1)")]
fn table_document(#[case] description: &str, #[case] expected: &str) {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.active_sheet_mut();
    sheet.cell_mut("A1").set_value("${entry.description}");
    sheet.cell_mut("A2").set_value("${x}");
    let mut document = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut document).unwrap();
    let lines = [description, "Two"].map(|text| php_array!["entry.description" => text]);
    let values = php_array!["x" => Value::from("sum")];
    let table = xlsx::render(&document, "Title", &values, &lines, &[]).unwrap();
    let table = umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(table), true).unwrap();
    let sheet = table.active_sheet();
    let cells = ["A1", "A2", "A3"].map(|cell| {
        let cell = sheet.cell(cell).unwrap();
        (cell.value().into_owned(), cell.is_formula())
    });
    let text = |text: &str| (text.to_owned(), false);
    assert_eq!([text(expected), text("Two"), text("sum")], cells);
}

/// The sheet of an `OpenDocument` workbook after its names have their values.
fn open_sheet(rows: &str, lines: &[&str]) -> String {
    let mut document = ZipWriter::new(Cursor::new(Vec::new()));
    document
        .start_file(OPEN_PART, SimpleFileOptions::default())
        .unwrap();
    let content = format!(r#"<table:table table:name="A">{rows}</table:table>"#);
    document.write_all(content.as_bytes()).unwrap();
    let document = document.finish().unwrap().into_inner();
    let values = php_array!["x" => "1 < 2", "y" => "a\nb", "n" => "007", "f" => "1.50"];
    let lines: Vec<_> = lines
        .iter()
        .map(|text| php_array!["entry.description" => *text])
        .collect();
    let document = ods::render(&document, "B's", &values, &lines, &[]).unwrap();
    let mut document = ZipArchive::new(Cursor::new(document)).unwrap();
    let mut text = String::new();
    let mut part = document.by_name(OPEN_PART).unwrap();
    part.read_to_string(&mut text).unwrap();
    let text = text.replace("&apos;", "'");
    let text = text.strip_prefix(r#"<table:table table:name="B's">"#);
    let text = text
        .or(Some(""))
        .and_then(|text| text.strip_suffix("</table:table>"));
    text.unwrap_or_default().to_owned()
}

/// A row with one cell.
fn open_row(attributes: &str, content: &str) -> String {
    format!(
        "<table:table-row><table:table-cell{attributes}>{content}</table:table-cell></table:table-row>"
    )
}

#[rstest]
#[case::text("${x}", " office:value-type=\"string\"", "<text:p>1 &lt; 2</text:p>")]
#[case::name_in_parts(
    "$<text:span>{x</text:span>}",
    " office:value-type=\"string\"",
    "<text:p>1 &lt; 2</text:p>"
)]
#[case::line_end(
    "${y}",
    " office:value-type=\"string\"",
    "<text:p>a</text:p><text:p>b</text:p>"
)]
#[case::number(
    "${f}",
    " office:value-type=\"float\" office:value=\"1.5\"",
    "<text:p>1.50</text:p>"
)]
#[case::code("${n}", " office:value-type=\"string\"", "<text:p>007</text:p>")]
#[case::spaces(
    "a  ${f}",
    " office:value-type=\"string\"",
    "<text:p>a <text:s/>1.50</text:p>"
)]
#[case::unknown_name("${z}", " office:value-type=\"string\"", "<text:p>${z}</text:p>")]
fn open_cell(#[case] text: &str, #[case] attributes: &str, #[case] content: &str) {
    let row = open_row(
        " office:value-type=\"string\"",
        &format!("<text:p>{text}</text:p>"),
    );
    assert_eq!(open_row(attributes, content), open_sheet(&row, &[]));
}

#[rstest]
#[case::below("[.A2]", "[.A3]")]
#[case::above("[.A1]", "[.A1]")]
#[case::range("SUM([.A1:.B2])", "SUM([.A1:.B3])")]
#[case::fixed("[.$A$2]", "[.$A$3]")]
#[case::own_name("[$A.A2]", "[$'B''s'.A3]")]
#[case::other_sheet("[$C.A2:.A3]", "[$C.A2:.A3]")]
#[case::text("&quot;[.A2]&quot;", "&quot;[.A2]&quot;")]
fn open_formula(#[case] formula: &str, #[case] expected: &str) {
    let line = open_row("", "<text:p>${entry.description}</text:p>");
    let formula = open_row(
        &format!(" table:formula=\"of:={formula}\""),
        "<text:p>1</text:p>",
    );
    let sheet = open_sheet(&format!("{line}{formula}"), &["One", "=1+1"]);
    let cell = |text: &str| {
        open_row(
            " office:value-type=\"string\"",
            &format!("<text:p>{text}</text:p>"),
        )
    };
    let expected = open_row(&format!(" table:formula=\"of:={expected}\""), "");
    assert_eq!(cell("One") + &cell("=1+1") + &expected, sheet);
}
