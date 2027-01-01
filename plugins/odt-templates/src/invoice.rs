//! `Invoice/OdtInvoiceRenderer.php`: an invoice from a text document.

use kimai_rs::invoice::document::OwnRenderer;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};

use crate::document::{self, CONTENT_TYPE, EXTENSION};

pub(crate) struct OdtInvoice;

impl OwnRenderer for OdtInvoice {
    fn extension(&self) -> &'static str {
        EXTENSION
    }

    fn group(&self) -> &'static str {
        "ODT"
    }

    fn content_type(&self) -> &'static str {
        CONTENT_TYPE
    }

    fn render(
        &self,
        document: &[u8],
        values: &PhpArray,
        lines: &[PhpArray],
    ) -> Result<Vec<u8>, Thrown> {
        document::render(document, values, lines)
    }
}
