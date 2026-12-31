//! A port of [`SimpleAccountingBundle`](https://github.com/DavidGom1/SimpleAccountingBundle).
//!
//! The amounts that customers paid for a project, and what is still open.
//!
//! The pages of the original are open for each user, and another website can
//! delete an entry. Here they need the right to see invoices, and a request
//! from another website is refused.

mod controller;
mod entry;

use std::sync::Arc;

use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{PERMISSION, ROUTE};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The original also has the same table in two migrations, because the name of
/// the first one was wrong.
static MIGRATIONS: [Migration; 2] = [
    Migration::new(
        "20260110121252",
        include_str!("../migrations/Version20260110121252.sql"),
    ),
    Migration::new(
        "20260311143400",
        include_str!("../migrations/Version20260311143400.sql"),
    ),
];

/// The plugin.
pub struct SimpleAccounting;

impl Plugin for SimpleAccounting {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SimpleAccountingBundle",
            name: "SimpleAccountingBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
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

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_simple_accounting",
            namespace: "SimpleAccountingBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if !is_granted(PERMISSION, &Value::Null)? {
            return Ok(());
        }
        let icon = "fas fa-file-invoice";
        let mut item = MenuItem::page("simple_accounting", "menu.simple_accounting", ROUTE, icon);
        item.add(MenuItem::page(
            "simple_accounting_dashboard",
            "menu.create_simple_invoice",
            ROUTE,
            "fas fa-plus-circle",
        ));
        menu.main.push(item);
        Ok(())
    }
}
