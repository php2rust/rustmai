//! A port of [`InvoiceEmailerBundle`](https://github.com/wesley-dean/kimai-email-plugin).
//!
//! Sends the file of an invoice to the customer. The list of the invoices has
//! a button for a page that shows the mail first. With the variable
//! `INVOICE_EMAILER_AUTO_SEND=1`, each new invoice goes out immediately.
//!
//! The plugin `invoice-emailer` has the same id, so a program can have only
//! one of the two.

mod automatic;
mod controller;
mod service;

use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::invoice::entity::CANCELED;
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, Thrown, Value, php_array};
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The permission for the button and for the mail after a new invoice.
const PERMISSION: &str = "email_invoice";

/// The plugin.
pub struct InvoiceEmail;

impl Plugin for InvoiceEmail {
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

    /// `InvoiceActionsSubscriber::onActions($event)`.
    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        let subject = buttons.payload.get(&Key::from("invoice"));
        let Some((subject, invoice)) =
            subject.and_then(|subject| Some((subject, subject.as_object()?)))
        else {
            return Ok(());
        };
        if buttons.name != "invoice" || read_text(invoice, "status")? == CANCELED {
            return Ok(());
        }
        let Some(customer) = related(invoice, "customer")? else {
            return Ok(());
        };
        let customer = Value::Object(customer);
        let rules = [
            (PERMISSION, &Value::Null),
            ("view_invoice", subject),
            ("access", &customer),
        ];
        for (permission, subject) in rules {
            if !(context.is_granted)(permission, subject)? {
                return Ok(());
            }
        }
        let url = context.path(controller::CONFIRM, php_array!["id" => id(invoice)?])?;
        if !actions.is_empty() {
            actions.add_divider();
        }
        actions.add(
            PERMISSION,
            php_array!["url" => url, "title" => "invoice.emailer_send", "icon" => "mail"],
        );
        Ok(())
    }

    /// `AutomaticInvoiceEmailSubscriber::onInvoiceCreated($event)`.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        if event.kind != Kind::Invoice || event.moment != Moment::Create {
            return Ok(());
        }
        if let Some(services) = event.services().filter(|_| automatic::is_enabled()) {
            for invoice in event.records {
                automatic::send(&services, invoice);
            }
        }
        Ok(())
    }
}
