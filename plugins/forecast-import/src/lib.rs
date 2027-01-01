//! A port of [`ForecastImportBundle`](https://github.com/Angrycreative/forecastapp-to-kimai-planner).
//!
//! Imports the plans of Harvest Forecast into the plugin with the weekly
//! planner.

mod client;
mod command;
mod controller;
mod data;
mod entity;
mod form;
mod importer;
mod mapping;
mod plan;
mod preview;
mod reservation;
mod store;
mod suggester;
mod target;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::Import;
use crate::controller::{PERMISSION, ROUTE};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 6] = [
    Migration::new(
        "20261106000000",
        include_str!("../migrations/Version20261106000000.sql"),
    ),
    Migration::new(
        "20261106100000",
        include_str!("../migrations/Version20261106100000.sql"),
    ),
    Migration::new(
        "20261109000000",
        include_str!("../migrations/Version20261109000000.sql"),
    ),
    Migration::new(
        "20261110000000",
        include_str!("../migrations/Version20261110000000.sql"),
    ),
    Migration::new(
        "20261111000000",
        include_str!("../migrations/Version20261111000000.sql"),
    ),
    Migration::new(
        "20261112000000",
        include_str!("../migrations/Version20261112000000.sql"),
    ),
];

/// The pages below the first one.
const PAGES: &[&str] = &[
    "forecast_import_people",
    "forecast_import_projects",
    "forecast_import_preview",
    "forecast_import_edit_person",
    "forecast_import_edit_project",
    "forecast_import_tentative",
];

/// The plugin.
pub struct ForecastImport;

impl Plugin for ForecastImport {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ForecastImportBundle",
            name: "ForecastImport",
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

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_forecast_import",
            namespace: "KimaiPlugin\\ForecastImportBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(Import)?])
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let icon = "fas fa-file-import";
            let item = MenuItem::page(ROUTE, "forecast_import.title", ROUTE, icon);
            menu.system.add(item.with_child_routes(PAGES));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }
}
