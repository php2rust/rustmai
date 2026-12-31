//! A port of [`InvoiceFormatFixationBundle`](https://www.kimai.org/store/keleo-invoice-format-fixation-bundle.html).
//!
//! The dates and the amounts of all invoices have the format of one language.

use kimai_rs::form::entity::LANGUAGE_TYPE;
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::model::Model;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_validator::exception::Error;

kimai_rs::plugin_translations!();

const LANGUAGE: &str = "invoice.formatter_language";

/// The plugin.
pub struct InvoiceFormatFixation;

impl Plugin for InvoiceFormatFixation {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "InvoiceFormatFixationBundle",
            name: "Invoice format fixation",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        let section = sections
            .iter_mut()
            .find(|section| section.name == "invoice");
        if let Some(section) = section {
            let help = "help.invoice.formatter_language";
            let setting = Setting::new(LANGUAGE, LANGUAGE_TYPE).option("help", help);
            section.settings.push(setting.optional());
        }
        Ok(())
    }

    fn before_invoice(&self, model: &mut Model<'_>, _: &Document) -> Result<(), Thrown> {
        if let Value::String(language) = model.configuration.find(LANGUAGE)
            && Value::String(language.clone()).is_truthy()
        {
            model.format_language = language.to_string_lossy().into_owned();
        }
        Ok(())
    }
}
