//! A port of [`KimaiStripeConnectorBundle`](https://github.com/wesley-dean/kimai-stripe-connector).
//!
//! Each new invoice gets an address at Stripe for its payment. Two commands
//! find the payments and remove the addresses that no invoice has.
//!
//! An invoice number that has only digits stops the commands of the PHP
//! plugin. Here it works.

mod cleanup;
mod command;
mod configuration;
mod evidence;
mod metadata;
mod money;
mod outcome;
mod payment_link;
mod reconciliation;
mod store;
mod stripe;

use kimai_rs::command::command;
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::model::{Model, Purpose};
use kimai_rs::plugin::{Metadata, Plugin};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;

use crate::command::{Cleanup, Reconcile};
use crate::configuration::Configuration;

/// `PaymentLinkInvoiceModelHydrator::OPTION_KEY`.
const OPTION: &str = "kimai_stripe_connector.payment_url";
/// The name of the address in the templates for invoices.
const ADDRESS: &str = "invoice.stripe.payment_url";

/// The plugin.
pub struct KimaiStripeConnector;

impl Plugin for KimaiStripeConnector {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "KimaiStripeConnectorBundle",
            name: "Kimai Stripe Connector",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(Cleanup)?, command(Reconcile)?])
    }

    /// `InvoicePaymentLinkSubscriber`. Without an address, there is no invoice.
    fn before_invoice(&self, model: &mut Model<'_>, _: &Document) -> Result<(), Thrown> {
        if model.purpose == Purpose::Preview {
            return Ok(());
        }
        let configuration = Configuration::load().map_err(|reason| {
            let text = format!("Stripe Payment Link configuration is invalid: {reason}");
            payment_link::failure(&text)
        })?;
        if let Some(access) = configuration.payment_links {
            let url = payment_link::url(model, access)?;
            model.options.insert(OPTION, url.into());
        }
        Ok(())
    }

    /// `PaymentLinkInvoiceModelHydrator`.
    fn invoice_values(&self, model: &Model<'_>) -> Result<PhpArray, Thrown> {
        let mut values = PhpArray::new();
        if let Some(url) = model.options.get(&Key::from(OPTION)) {
            values.insert(ADDRESS, Value::clone(url));
        }
        Ok(values)
    }
}
