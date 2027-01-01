//! A port of [`RevenueBundle`](https://github.com/BeckeBauer/RevenueBundle).
//!
//! An invoice can have more than one payment, a rest that is written off, and
//! corrections. A page shows the revenue by the day of each payment.
//!
//! All amounts are in cents here. The original has decimal numbers, which it
//! rounds after each sum.

mod account;
mod command;
mod controller;
mod correction;
mod edit_form;
mod field;
mod filter;
mod form;
mod invoice;
mod ledger;
mod repository;
mod sums;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::invoice::entity::{NEW, PENDING};
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::own_field::{FieldContext, Location, OwnField, Owner};
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::Backfill;
use crate::invoice::Invoice;
use crate::ledger::Ledger;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The permission for the page.
const VIEW: &str = "view_invoice_revenue";
/// `AutoPendingSubscriber::SETTING`: new invoices become `pending`.
const AUTO_PENDING: &str = "revenue.auto_pending";

fn is_automatic(configuration: &SystemConfiguration) -> bool {
    configuration.find(AUTO_PENDING).is_truthy()
}

/// The plugin.
pub struct Revenue;

impl Plugin for Revenue {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "RevenueBundle",
            name: "Revenue",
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(Backfill)?])
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![
            Arc::new(form::RevenueForm),
            Arc::new(form::FilterType),
            Arc::new(form::PaymentListType),
            Arc::new(form::PaymentType),
            Arc::new(form::DownloadType),
        ]
    }

    fn form_themes(&self) -> &'static [&'static str] {
        &["@Revenue/form.html.twig"]
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(edit_form::InvoiceEdit(Arc::clone(context)))]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let mut sections = sections.iter_mut();
        if let Some(section) = sections.find(|section| section.name == "invoice") {
            section.settings.push(
                Setting::new(AUTO_PENDING, YES_NO_TYPE)
                    .message("invoice_payment.auto_pending")
                    .option("help", "invoice_payment.auto_pending_help"),
            );
        }
        Ok(())
    }

    /// The item is after the times, of which each can be missing.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if !is_granted(VIEW, &Value::Null)? {
            return Ok(());
        }
        let is_before =
            |item: &MenuItem| ["dashboard", "favorites", "times"].contains(&item.identifier());
        let place = menu.main.iter().rposition(is_before);
        let name = "invoice_revenue";
        let item = MenuItem::page(name, "revenue.title", name, "fas fa-chart-line");
        menu.main.insert(place.map_or(0, |place| place + 1), item);
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        owner: Owner,
        entity: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner == Owner::Invoice {
            field::all(&Invoice(entity.clone()))
        } else {
            Ok(Vec::new())
        }
    }

    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        let is_invoice = owner == Owner::Invoice;
        Ok(is_invoice.then(field::columns).unwrap_or_default())
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let Some(services) = event.services().filter(|_| event.kind == Kind::Invoice) else {
            return Ok(());
        };
        let ledger = Ledger::new(&services.database, &services.configuration);
        for invoice in event.records {
            let invoice = Invoice(invoice.clone());
            match event.moment {
                Moment::UpdatePre => ledger.synchronize(&invoice)?,
                Moment::UpdatePost => {
                    ledger.apply_changes(&invoice)?;
                    ledger.update_refunds(&invoice)?;
                }
                Moment::Delete => ledger.remove_links(&invoice)?,
                Moment::Create if invoice.is(&[NEW])? && is_automatic(&services.configuration) => {
                    ledger.change(&invoice, PENDING)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
