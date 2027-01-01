//! A port of [`KanbanBundle`](https://github.com/mattheusrocha2/kimai-kanban-bundle).
//!
//! Each project has a board with lists of tasks. A task has a checklist and
//! pictures, and its timer makes usual records.

mod boards;
mod files;
mod store;
mod tasks;
mod tracking;

use std::sync::Arc;

use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin, PublicFile};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_files!();
kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The rights of the plugin.
const VIEW: &str = "view_kanban";
const CREATE: &str = "create_kanban";
const EDIT: &str = "edit_kanban";
const DELETE: &str = "delete_kanban";

static MIGRATIONS: [Migration; 5] = [
    Migration::new(
        "20260818120000",
        include_str!("../migrations/Version20260818120000.sql"),
    ),
    Migration::new(
        "20260819000000",
        include_str!("../migrations/Version20260819000000.sql"),
    ),
    Migration::new(
        "20260819010000",
        include_str!("../migrations/Version20260819010000.sql"),
    ),
    Migration::new(
        "20260819020000",
        include_str!("../migrations/Version20260819020000.sql"),
    ),
    Migration::new(
        "20260819030000",
        include_str!("../migrations/Version20260819030000.sql"),
    ),
];

/// The plugin.
pub struct Kanban;

impl Plugin for Kanban {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "KanbanBundle",
            name: "Kanban & Tarefas",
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
        vec![boards::class(services), tasks::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn files(&self) -> &'static [PublicFile] {
        FILES
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "kanban_bundle_migration_versions",
            namespace: "KimaiPlugin\\KanbanBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    /// `MenuSubscriber::onMainMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(VIEW, &Value::Null)? {
            let (label, route) = ("menu.kanban", boards::PROJECTS);
            let item = MenuItem::page("kanban", label, route, "fas fa-columns");
            menu.main.push(item);
        }
        Ok(())
    }
}
