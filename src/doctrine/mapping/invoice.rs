//! `src/Entity/InvoiceTemplate.php`. The invoices are not ported: here are
//! only the properties that a form with a select box reads.

use super::INVOICE_TEMPLATE;
use super::property::{self, Property, class_attributes, unique};

/// Declares `InvoiceTemplate`.
pub fn declare() {
    property::declare(
        INVOICE_TEMPLATE,
        class_attributes(INVOICE_TEMPLATE, "kimai2_invoice_templates").class(unique(&["name"])),
        vec![Property::id(), Property::text("name", "name", 60, false)],
    );
}
