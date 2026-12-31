//! The parts of the plugin for invoices.

use kimai_rs::doctrine::entity::{id_of, read, read_text};
use kimai_rs::invoice::calculator::{Calculator, sum};
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::item::Item;
use kimai_rs::invoice::model::Model;
use kimai_rs::invoice::number::{Context, NumberGenerator};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::event_log;

/// The document of this plugin, and its name without the extensions.
const DOCUMENT: &str = "example.html.twig";
const DOCUMENT_ID: &str = "example";

/// One line for each category, with the category as description.
pub(crate) struct CategoryCalculator;

impl Calculator for CategoryCalculator {
    fn id(&self) -> &'static str {
        "example"
    }

    fn lines(&self, records: &[Timesheet]) -> Result<Vec<Item>, Thrown> {
        let category = |record: &Timesheet| read_text(record.object(), "category");
        sum(records, category, |item, record| {
            item.description = Some(category(record)?);
            Ok(())
        })
    }
}

/// The id of the customer and the date.
pub(crate) struct CustomerNumber;

impl NumberGenerator for CustomerNumber {
    fn id(&self) -> &'static str {
        "example"
    }

    fn number(&self, context: &Context<'_>) -> Result<String, Thrown> {
        let id = id_of(context.customer)?.unwrap_or_default();
        Ok(format!("EX{id}/{}", context.date.format("Ymd")))
    }
}

pub(crate) fn document() -> Document {
    Document::plugin(
        DOCUMENT,
        "@Example/invoice/example.html.twig",
        include_str!("../templates/invoice/example.html.twig"),
    )
}

/// The number of the records.
fn count(model: &Model<'_>) -> i64 {
    i64::try_from(model.records.len()).unwrap_or(i64::MAX)
}

pub(crate) fn values(model: &Model<'_>) -> Result<PhpArray, Thrown> {
    let title = read_text(&model.template, "title")?;
    Ok(php_array![
        "example.records" => count(model),
        "template.title" => format!("{title} (example)"),
    ])
}

pub(crate) fn line_values(model: &Model<'_>, item: &Item) -> Result<PhpArray, Thrown> {
    let mut text = read(&model.customer, "name")?;
    if let (Some(name), Some(amount)) = (
        text.to_php_string(),
        Value::Float(item.amount).to_php_string(),
    ) {
        let [name, amount] = [&name, &amount].map(|text| text.to_string_lossy());
        text = format!("{name}: {amount}").into();
    }
    Ok(php_array!["entry.example" => text])
}

pub(crate) fn before(model: &Model<'_>, document: &Document) -> Result<(), Thrown> {
    let records = count(model).to_string();
    event_log::add(
        model.database,
        "InvoicePreRenderEvent",
        &records,
        document.id(),
    )
}

pub(crate) fn after(
    model: &Model<'_>,
    document: &Document,
    content: &mut Vec<u8>,
) -> Result<(), Thrown> {
    if document.id() == DOCUMENT_ID {
        content.extend(format!("<!-- {} -->", model.number()?).into_bytes());
    }
    Ok(())
}
