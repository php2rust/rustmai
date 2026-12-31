//! A port of [`GradesReviewsBundle`](https://github.com/smart-sites/GradesReviewsBundle).
//!
//! Asks a customer for a review with Grades.com after a new or a paid invoice.

mod client;
mod command;
mod settings;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::doctrine::entity::{id_of, read, related, text};
use kimai_rs::form::FormContext;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_validator::exception::Error;

use crate::client::{is_email, is_valid_uuid, send};
use crate::settings::{
    API_KEY, ApiKeyType, BUSINESS, CREATED, ENABLED, PAID, Settings, TRIGGER, section,
};

kimai_rs::plugin_translations!();

/// The first of the fields of a customer with a text.
fn first_text(customer: &Object, fields: [&str; 2]) -> Result<Option<String>, Thrown> {
    for field in fields {
        let value = read(customer, field)?;
        if value.is_truthy() {
            return Ok(text(&value));
        }
    }
    Ok(None)
}

/// `requestReview($invoice)`.
fn request_review(settings: &Settings, invoice: &Object) -> Result<(), Thrown> {
    if !settings.is_enabled {
        return Ok(());
    }
    let (Some(id), Some(customer)) = (id_of(invoice)?, related(invoice, "customer")?) else {
        return Ok(());
    };
    if settings.key.is_empty() || !is_valid_uuid(&settings.business) {
        tracing::warn!(
            invoice = id,
            "Grades.com review request skipped: the API key or business ID is missing in the \
             system settings."
        );
        return Ok(());
    }
    let email = first_text(&customer, ["email", "invoiceEmail"])?.unwrap_or_default();
    let email = email.trim();
    if !is_email(email) {
        tracing::info!(
            invoice = id,
            "Grades.com review request skipped: the customer has no valid email address."
        );
        return Ok(());
    }
    let name = first_text(&customer, ["contact", "name"])?;
    let reference = format!("kimai-invoice-{id}");
    let outcome = send(
        &settings.key,
        &settings.business,
        email,
        name.as_deref(),
        &reference,
    );
    let Some(outcome) = outcome else {
        tracing::warn!(
            invoice = id,
            "Grades.com review request failed before sending."
        );
        return Ok(());
    };
    let (status, code) = (outcome.status, outcome.code.as_deref().unwrap_or_default());
    if outcome.has_failed() {
        tracing::warn!(
            invoice = id,
            status,
            code,
            "Grades.com review request failed."
        );
    } else {
        let name = outcome.name;
        tracing::info!(
            invoice = id,
            status,
            code,
            "Grades.com review request: {name}."
        );
    }
    Ok(())
}

/// The plugin.
pub struct GradesReviews;

impl Plugin for GradesReviews {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "GradesReviewsBundle",
            name: "Grades.com Reviews",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        vec![
            (ENABLED, false.into()),
            (API_KEY, "".into()),
            (BUSINESS, "".into()),
            (TRIGGER, PAID.into()),
        ]
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::ListBusinesses)?])
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        sections.push(section()?);
        Ok(())
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(ApiKeyType(Arc::clone(context)))]
    }

    /// `InvoiceSubscriber`.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let trigger = match event.moment {
            Moment::Create => CREATED,
            Moment::StatusChanged => PAID,
            _ => return Ok(()),
        };
        let Some(services) = event.services().filter(|_| event.kind == Kind::Invoice) else {
            return Ok(());
        };
        let settings = Settings::of(&services.configuration);
        if settings.trigger != trigger {
            return Ok(());
        }
        for invoice in event.records {
            let is_paid = text(&read(invoice, "status")?).as_deref() == Some(PAID);
            if trigger == CREATED || (is_paid && event.previous_status != Some(PAID)) {
                request_review(&settings, invoice)?;
            }
        }
        Ok(())
    }
}
