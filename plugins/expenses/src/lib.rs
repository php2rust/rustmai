//! A port of [`KimaiExpensesCommunityBundle`](https://github.com/schrauger/KimaiExpensesCommunityBundle).
//!
//! The users enter their expenses, such as the miles that they drove. The
//! invoices of the customer have a line for each expense.

mod controller;
mod entity;
mod form;
mod invoice;
mod repository;

use std::sync::Arc;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::form::FormContext;
use kimai_rs::invoice::entry::Entry;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::repository::query::TimesheetQuery;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{EXPENSE_ROUTE, VIEW};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20260812180000",
    include_str!("../migrations/Version20260812180000.sql"),
)];

/// The plugin.
pub struct Expenses;

impl Plugin for Expenses {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "KimaiExpensesCommunityBundle",
            name: "Mileage & Expense Tracking",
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
        controller::classes(services)
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_kimai_expenses_community",
            namespace: "KimaiPlugin\\KimaiExpensesCommunityBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(VIEW, &Value::Null)? {
            let page = MenuItem::page(EXPENSE_ROUTE, "Expenses", EXPENSE_ROUTE, "fas fa-receipt");
            menu.main.push(page);
        }
        Ok(())
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn invoice_entries(
        &self,
        database: &RequestDatabase,
        query: &TimesheetQuery,
    ) -> Result<Vec<Entry>, Thrown> {
        invoice::entries(database, query)
    }

    fn export_invoice_entries(
        &self,
        database: &RequestDatabase,
        entries: &[Entry],
    ) -> Result<(), Thrown> {
        invoice::set_exported(database, entries)
    }
}
