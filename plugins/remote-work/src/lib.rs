//! A port of [`RemoteWorkBundle`](https://github.com/kevinpapst/RemoteWorkBundle).
//!
//! The days that a user works at home or on a business trip. A manager can
//! approve them, and a calendar server can get them.

mod buttons;
mod calendar;
mod client;
mod controller;
mod entity;
mod form;
mod kind;
mod rules;
mod service;
mod settings;
mod working_time;

use std::sync::Arc;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{EntityClass, Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::validator::RuleContext;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{ROUTE, VIEW};
use crate::form::RemoteWorkForm;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20260128000000",
    include_str!("../migrations/Version20260128000000.sql"),
)];

/// The plugin.
pub struct RemoteWork;

impl Plugin for RemoteWork {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "RemoteWorkBundle",
            name: "Remote Work",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        settings::defaults()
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
            table: "bundle_migration_remote_work",
            namespace: "KimaiPlugin\\RemoteWorkBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn validators(
        &self,
        rules: &Arc<RuleContext>,
    ) -> Vec<(String, Arc<dyn ConstraintValidatorInterface>)> {
        vec![rules::validator(rules)]
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(RemoteWorkForm)]
    }

    /// `EventSubscriber/SystemConfigurationSubscriber.php`.
    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section());
        Ok(())
    }

    /// `EventSubscriber/MenuSubscriber.php`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if !is_granted(VIEW, &Value::Null)? {
            return Ok(());
        }
        if let Some(contract) = menu.item("contract") {
            contract.add(MenuItem::page(ROUTE, ROUTE, ROUTE, "fas fa-home"));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        buttons::add(buttons, actions)
    }

    fn change_working_times(
        &self,
        database: &RequestDatabase,
        user: &User,
        year: &mut Year,
        until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        working_time::add(database, user, year, until)
    }

    /// `DependencyInjection/Compiler/IconsCompilerPass.php`.
    fn icons(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("homeoffice", "fas fa-home"),
            ("business_trip", "fas fa-car"),
        ]
    }

    /// `EventSubscriber/ThemeSubscriber.php`.
    fn content(&self, place: Place, _: &PageView<'_>) -> Result<String, Error> {
        Ok(if place == Place::Stylesheet {
            format!("<style>\n{}</style>", include_str!("style.css"))
        } else {
            String::new()
        })
    }

    fn content_priority(&self) -> i32 {
        100
    }
}
