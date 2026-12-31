//! `src/Entity/Invoice.php`, `src/Entity/InvoiceTemplate.php` and their
//! custom fields.

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::mapping::attributes::Column;

use super::meta::declare_meta;
use super::property::{self, Property, class_attributes, column, join_column, unique};
use super::{CUSTOMER, INVOICE, INVOICE_META, INVOICE_TEMPLATE, INVOICE_TEMPLATE_META, USER};

/// A column for a number with a length.
fn due_days() -> Column {
    Column {
        length: Some(3),
        ..column("due_days", "integer")
    }
}

/// The properties of `Invoice`.
fn invoice_properties() -> Vec<Property> {
    let amount = |name: &str| {
        let column = column(name, "float");
        Property::with_default(name, "float", Value::Float(0.0), column)
    };
    let created_at = column("created_at", "datetime");
    vec![
        Property::id(),
        Property::text("invoiceNumber", "invoice_number", 50, false),
        Property::long_text("comment", "comment"),
        Property::many_to_one("customer", CUSTOMER, None, join_column(false, "CASCADE")),
        Property::many_to_one("user", USER, None, join_column(false, "CASCADE")),
        Property::nullable("createdAt", "DateTime", vec![created_at.into()]),
        Property::text("timezone", "timezone", 64, false),
        amount("total"),
        amount("tax"),
        Property::text("currency", "currency", 3, false),
        Property::with_default("dueDays", "int", Value::Int(30), due_days()),
        amount("vat"),
        Property::text("status", "status", 20, false).starts_with("new".into()),
        Property::text("invoiceFilename", "invoice_filename", 150, false),
        Property::unmapped("localized", "bool", Value::Bool(false)),
        Property::optional("paymentDate", "DateTime", "payment_date", "date"),
        Property::one_to_many("meta", INVOICE_META, "invoice"),
    ]
}

/// The properties of `InvoiceTemplate`.
fn template_properties() -> Vec<Property> {
    let service = |name: &str, column_name: &str| {
        Property::text(name, column_name, 20, false).starts_with("default".into())
    };
    vec![
        Property::id(),
        Property::text("name", "name", 60, false),
        Property::text("title", "title", 255, false),
        Property::text("company", "company", 255, true),
        Property::text("vatId", "vat_id", 50, true),
        Property::long_text("address", "address"),
        Property::long_text("contact", "contact"),
        Property::nullable("dueDays", "int", vec![due_days().into()]).starts_with(Value::Int(30)),
        Property::nullable("vat", "float", vec![column("vat", "float").into()])
            .starts_with(Value::Float(0.0)),
        service("calculator", "calculator"),
        service("numberGenerator", "number_generator"),
        service("renderer", "renderer"),
        Property::long_text("paymentTerms", "payment_terms"),
        Property::long_text("paymentDetails", "payment_details"),
        Property::text("language", "language", 35, false).starts_with("en".into()),
        Property::many_to_one("customer", CUSTOMER, None, join_column(true, "SET NULL")),
        Property::one_to_many("meta", INVOICE_TEMPLATE_META, "template"),
    ]
}

/// Declares `Invoice`, `InvoiceTemplate` and their custom fields.
pub fn declare() {
    property::declare(
        INVOICE,
        class_attributes(INVOICE, "kimai2_invoices")
            .class(unique(&["invoice_number"]))
            .class(unique(&["invoice_filename"])),
        invoice_properties(),
    );
    declare_meta(INVOICE_META, "kimai2_invoices_meta", INVOICE, "invoice");
    property::declare(
        INVOICE_TEMPLATE,
        class_attributes(INVOICE_TEMPLATE, "kimai2_invoice_templates").class(unique(&["name"])),
        template_properties(),
    );
    declare_meta(
        INVOICE_TEMPLATE_META,
        "kimai2_invoice_templates_meta",
        INVOICE_TEMPLATE,
        "template",
    );
}
