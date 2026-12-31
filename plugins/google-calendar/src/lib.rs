//! A port of [`GoogleCalendarBundle`](https://github.com/vonbraunlabs/kimai-google-calendar-plugin).
//!
//! Lists the events of a Google calendar and the completed tasks of a period,
//! and makes time records of those that the user selects.

mod account;
mod client;
mod controller;
mod encryptor;
mod form;
mod import;
mod link;
mod rules;
mod target;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::client::{CLIENT_ID, CLIENT_SECRET};
use crate::controller::{PERMISSION, ROUTE};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20260928000000",
    include_str!("../migrations/Version20260928000000.sql"),
)];

/// The classes of the two tables.
static ENTITIES: [EntityClass; 2] = [account::ENTITY, link::ENTITY];

/// The plugin.
pub struct GoogleCalendar;

impl Plugin for GoogleCalendar {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "GoogleCalendarBundle",
            name: "Google Calendar",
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
            table: "kimai2_bundle_migration_google_calendar",
            namespace: "KimaiPlugin\\GoogleCalendarBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &ENTITIES
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::SettingsForm)]
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let page = MenuItem::page(ROUTE, "Google Calendar", ROUTE, "fab fa-google");
            match menu.times() {
                Some(times) => times.add(page),
                None => menu.main.push(page),
            }
        }
        Ok(())
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let settings = [
            (CLIENT_ID, "gcal.client_id"),
            (CLIENT_SECRET, "gcal.client_secret"),
        ];
        let settings = settings.map(|(name, label)| {
            Setting::new(name, text_type::CLASS)
                .message(label)
                .optional()
        });
        sections.push(Section::new("google_calendar", settings.into()).titled("gcal.title"));
        Ok(())
    }
}
