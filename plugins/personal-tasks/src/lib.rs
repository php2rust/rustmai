//! A port of [`PersonalTasksBundle`](https://github.com/bytequest-cl/Personal-Task-Bundle---ToDo-Kimai2-).
//!
//! Each user has a list of tasks, which are no time records.

mod controller;
mod form;
mod repository;
mod task;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;

kimai_rs::plugin_templates!();

/// `Resources/install/schema.sql`, which the original does not execute.
static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20260101000000",
    include_str!("../migrations/Version20260101000000.sql"),
)];

/// The plugin.
pub struct PersonalTasks;

impl Plugin for PersonalTasks {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "PersonalTasksBundle",
            name: "PersonalTasksBundle",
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

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_personal_tasks",
            namespace: "PersonalTasksBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &task::ENTITIES
    }

    fn change_menu(&self, menu: &mut MainMenu, _: Checker<'_, Error>) -> Result<(), Error> {
        let item = MenuItem::page("personal_tasks", "Mis Tareas", ROUTE, "fas fa-tasks");
        menu.main.push(item);
        Ok(())
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::TaskForm(Arc::clone(context)))]
    }
}
