//! A port of [`InvoiceEmailerBundle`](https://github.com/adkinteractive/kimai-invoice-emailer-plugin).
//!
//! Sends the file of an invoice to the customer: with a button in the list of
//! the invoices, or for each new invoice with a selected status.
//!
//! The button of the original also works for another website, which could send
//! mails with it. Here a request from another website is refused.

mod controller;
mod field;
mod service;

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::form::FormContext;
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING};
use kimai_rs::own_field::{Location, OwnField, Owner};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;
use crate::field::{MetaDateTimePickerType, is_sent, sent_date};
use crate::service::{EmailService, POST_STATUS, TRIGGER_STATUS};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The permission for the button and for the mail after a new invoice.
const PERMISSION: &str = "email_invoice";

/// The status of an invoice as a setting that can be empty.
fn status(name: &'static str, states: &[&str]) -> Setting {
    let choices = states.iter().map(|status| {
        let label = format!("status.{status}");
        (Key::from(label.as_str()), Value::from(*status))
    });
    Setting::new(name, choice_type::CLASS)
        .option("choices", choices.collect::<PhpArray>())
        .option("choice_translation_domain", "messages")
        .optional()
}

/// The plugin.
pub struct InvoiceEmailer;

impl Plugin for InvoiceEmailer {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "InvoiceEmailerBundle",
            name: "Invoice Emailer",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let section = sections
            .iter_mut()
            .find(|section| section.name == "invoice");
        if let Some(section) = section {
            section.settings.extend([
                status(TRIGGER_STATUS, &[NEW, PENDING]),
                status(POST_STATUS, &[NEW, PENDING, PAID]),
            ]);
        }
        Ok(())
    }

    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        let is_invoice = owner == Owner::Invoice;
        Ok(is_invoice.then(sent_date).into_iter().collect())
    }

    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        let is_invoice = owner == Owner::Invoice;
        Ok(is_invoice.then(sent_date).into_iter().collect())
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(MetaDateTimePickerType)]
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        let invoice = buttons.payload.get(&Key::from("invoice"));
        let Some(invoice) = invoice.and_then(Value::as_object) else {
            return Ok(());
        };
        if buttons.name != "invoice"
            || !(context.is_granted)(PERMISSION, &Value::Null)?
            || read_text(invoice, "status")? == CANCELED
        {
            return Ok(());
        }
        let title = if is_sent(invoice)? {
            "invoice.emailer_resend"
        } else {
            "invoice.emailer_send"
        };
        let url = context.path(ROUTE, php_array!["id" => id(invoice)?])?;
        actions.add_divider();
        actions.add(
            PERMISSION,
            php_array![
                "url" => url,
                "title" => title,
                "translation_domain" => "system-configuration",
            ],
        );
        Ok(())
    }

    /// `onInvoiceCreated($event)`. The event for another status, for which the
    /// original also has a function, does not exist in Kimai 2.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        if event.kind != Kind::Invoice || event.moment != Moment::Create {
            return Ok(());
        }
        let Some(services) = event.services() else {
            return Ok(());
        };
        if !services.is_granted(PERMISSION).unwrap_or(false) {
            return Ok(());
        }
        let service = EmailService::new(&services);
        for invoice in event.records {
            if service.is_wanted(invoice)? {
                service.send(invoice, None);
            }
        }
        Ok(())
    }
}
