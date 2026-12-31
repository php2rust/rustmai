//! A port of [`SwissQrBundle`](https://github.com/eudo1111/kimai-swiss-qr).
//!
//! Copyright (c) 2025 eudo1111, MIT.
//!
//! The QR code that an invoice in Switzerland has. The field for the payment
//! details of a template has the IBAN, and for an account of the QR system also
//! `/` and the number of the customer at the bank. A template for a page or a
//! PDF file uses the values `invoice.swiss_qr_code` and
//! `invoice.swiss_qr_reference`; a Word document or a workbook has
//! `${invoice.swiss_qr_code_png}` where the code must be.
//!
//! The original has its two templates as examples, which an administrator
//! copies. Here, they are in the list of the documents.
//!
//! Different from the original:
//!
//! - An `OpenDocument` workbook has the picture one time, in the cell with the
//!   name. The original writes it two times, and the second one is in the first
//!   cell without a text.
//! - A workbook also gets the picture when the name is an inline text, as some
//!   programs write it.
//! - A customer or an issuer without a postcode, city or country gives a
//!   message, where PHP stops with a `TypeError`.

mod bill;
mod code;

use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::model::Model;
use kimai_rs::invoice::picture::Picture;
use kimai_rs::plugin::{Metadata, Plugin};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};
use twig::loader::CompiledEntry;

use crate::bill::Bill;

kimai_rs::plugin_templates!();

/// The plugin.
pub struct SwissQr;

impl Plugin for SwissQr {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SwissQrBundle",
            name: "Swiss QR Code",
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
                "swiss-iban.html.twig",
                "@SwissQr/invoice/swiss-iban.html.twig",
                include_str!("../templates/invoice/swiss-iban.html.twig"),
            ),
            Document::plugin(
                "qr-template.html.twig",
                "@SwissQr/invoice/qr-template.html.twig",
                include_str!("../templates/invoice/qr-template.html.twig"),
            ),
        ]
    }

    /// `hydrate($model)`.
    fn invoice_values(&self, model: &Model<'_>) -> Result<PhpArray, Thrown> {
        let bill = Bill::of(model)?;
        Ok(php_array![
            "invoice.swiss_qr_reference" => bill.reference(),
            "invoice.swiss_qr_code" => code::encoded_svg(&code::picture(&bill)?)?,
            "template.payment_details" => bill.iban,
        ])
    }

    /// `materializePngPath()`.
    fn invoice_pictures(&self, model: &Model<'_>) -> Result<Vec<Picture>, Thrown> {
        let content = code::png(code::picture(&Bill::of(model)?)?)?;
        Ok(vec![Picture {
            name: "invoice.swiss_qr_code_png",
            content,
            millimeters: 46,
            pixels: 180,
            title: "Swiss QR-bill payment code",
        }])
    }
}
