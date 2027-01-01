//! A port of [`PlannerBundle`](https://github.com/happiness/PlannerBundle).
//!
//! A table with the planned work of each user by week, and a feed with the plan
//! of a user for other calendars.

mod calendar;
mod controller;
pub mod entity;
mod form;
pub mod holidays;
mod query;
pub mod repository;
mod service;
mod settings;
mod voter;
mod week;

use std::sync::Arc;

use kimai_rs::doctrine::execute;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, OwnVoter, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 8] = [
    Migration::new(
        "20260909000000",
        include_str!("../migrations/Version20260909000000.sql"),
    ),
    Migration::new(
        "20260914000000",
        include_str!("../migrations/Version20260914000000.sql"),
    ),
    Migration::new(
        "20261019000000",
        include_str!("../migrations/Version20261019000000.sql"),
    ),
    Migration::new(
        "20261030000000",
        include_str!("../migrations/Version20261030000000.sql"),
    ),
    Migration::new(
        "20261102000000",
        include_str!("../migrations/Version20261102000000.sql"),
    ),
    Migration::new(
        "20261102120000",
        include_str!("../migrations/Version20261102120000.sql"),
    ),
    Migration::new(
        "20261110180000",
        include_str!("../migrations/Version20261110180000.sql"),
    ),
    Migration::new(
        "20261111000000",
        include_str!("../migrations/Version20261111000000.sql"),
    ),
];

/// The pages below the table.
const PAGES: &[&str] = &[
    "planner_week",
    "planner_activity_create",
    "planner_activity_edit",
];
/// The pages below the list of reservations.
const RESERVATION_PAGES: &[&str] = &["planner_reservation_create", "planner_reservation_edit"];

/// The plugin.
pub struct Planner;

impl Plugin for Planner {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "PlannerBundle",
            name: "Planner",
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
            table: "bundle_migration_planner",
            namespace: "KimaiPlugin\\PlannerBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn voters(&self) -> &'static [&'static dyn OwnVoter] {
        &[&voter::PlannedActivityVoter]
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Weekly Planner", "_planner")]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section());
        Ok(())
    }

    /// `CalendarFeedHashingListener`: the stored tokens are hashed when this
    /// setting becomes active.
    fn setting_stored(
        &self,
        manager: &EntityManager,
        name: &str,
        value: &Value,
    ) -> Result<(), Thrown> {
        if name != calendar::HASH_TOKENS || *value != "1".into() {
            return Ok(());
        }
        let sql = calendar::HASH_PLAIN_TOKENS.trim_end();
        execute(manager, sql, &PhpArray::new()).map(drop)
    }

    fn preferences(&self, services: &Services, user: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(vec![settings::preference(services, user)?])
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("manage_reservations_planner", &Value::Null)? {
            let route = "planner_reservations";
            let icon = "fas fa-business-time";
            let item = MenuItem::page(route, "planner.reservations", route, icon);
            menu.admin.add(item.with_child_routes(RESERVATION_PAGES));
        }
        if is_granted("view_planner", &Value::Null)? {
            let icon = "fas fa-calendar-alt";
            let item = MenuItem::page("planner", "planner.title", "planner", icon);
            menu.main.push(item.with_child_routes(PAGES));
        }
        Ok(())
    }
}
