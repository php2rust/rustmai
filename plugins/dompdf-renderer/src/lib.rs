//! A port of [`DompdfRendererBundle`](https://github.com/alexleach/DompdfRendererBundle).
//!
//! The original makes the PDF files with Dompdf in place of mPDF, and has three
//! invoices for it. Here all PDF files come from one program, so the port has
//! only the invoices. Their header and footer are written as in the other
//! templates, because PHP code in a page and the text `__TPC__` are parts of
//! Dompdf. In `awesome-dompdf`, the name of the company is on each page and not
//! only on the first one.

use kimai_rs::invoice::document::Document;
use kimai_rs::plugin::{Metadata, Plugin};
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();

/// The plugin.
pub struct DompdfRenderer;

impl Plugin for DompdfRenderer {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "DompdfRendererBundle",
            name: "Alternative PDF Renderer",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn invoice_documents(&self) -> Vec<Document> {
        vec![
            Document::plugin(
                "awesome-dompdf.pdf.twig",
                "@DompdfRenderer/invoice/awesome-dompdf.pdf.twig",
                include_str!("../templates/invoice/awesome-dompdf.pdf.twig"),
            ),
            Document::plugin(
                "default-dompdf.pdf.twig",
                "@DompdfRenderer/invoice/default-dompdf.pdf.twig",
                include_str!("../templates/invoice/default-dompdf.pdf.twig"),
            ),
            Document::plugin(
                "test-default.pdf.twig",
                "@DompdfRenderer/invoice/test-default.pdf.twig",
                include_str!("../templates/invoice/test-default.pdf.twig"),
            ),
        ]
    }
}
