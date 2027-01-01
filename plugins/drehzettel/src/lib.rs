//! A port of [`DrehzettelBundle`](https://github.com/shrippen/kimai-drehzettel-bundle).

mod actions;
mod api;
mod api_error;
mod command;
mod controller;
mod domain;
mod engagements;
mod extension;
mod film;
mod film_time;
mod form;
mod keeper;
mod listener;
mod lock;
mod mail;
mod model;
mod notes;
mod page;
mod pending;
mod records;
mod sheet;
mod store;
mod views;
mod working_time;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::error::exception;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Event, Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::timesheet::calculators::RecordCalculator;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::page::{MANAGE, OWN};
use crate::store::Store;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

pub(crate) static MIGRATIONS: [Migration; 12] = [
    Migration::new(
        "20260922000000",
        include_str!("../migrations/Version20260922000000.sql"),
    ),
    Migration::new(
        "20260923000000",
        include_str!("../migrations/Version20260923000000.sql"),
    ),
    Migration::new(
        "20260924000000",
        include_str!("../migrations/Version20260924000000.sql"),
    ),
    Migration::new(
        "20260924120000",
        include_str!("../migrations/Version20260924120000.sql"),
    ),
    Migration::new(
        "20260925000000",
        include_str!("../migrations/Version20260925000000.sql"),
    ),
    Migration::new(
        "20260926000000",
        include_str!("../migrations/Version20260926000000.sql"),
    ),
    Migration::new(
        "20260927000000",
        include_str!("../migrations/Version20260927000000.sql"),
    ),
    Migration::new(
        "20260929000000",
        include_str!("../migrations/Version20260929000000.sql"),
    ),
    Migration::new(
        "20260929120000",
        include_str!("../migrations/Version20260929120000.sql"),
    ),
    Migration::new(
        "20261002000000",
        include_str!("../migrations/Version20261002000000.sql"),
    ),
    Migration::new(
        "20261029000000",
        include_str!("../migrations/Version20261029000000.sql"),
    ),
    Migration::new(
        "20261222000000",
        include_str!("../migrations/Version20261222000000.sql"),
    ),
];

/// `UpdateCheck::SETTING`.
pub(crate) const UPDATE_CHECK: &str = "drehzettel.update_check";

/// The signed-in user has an engagement.
fn has_engagement(database: &RequestDatabase) -> Result<bool, Error> {
    let store = Store(database);
    if !store.is_current()? {
        return Ok(false);
    }
    let services = database.services();
    let user = services.map(|services| services.current_user()).transpose();
    match user.map_err(|error| exception(&error))?.flatten() {
        Some(user) => Ok(store.has_engagement(user.id())?),
        None => Ok(false),
    }
}

/// The plugin.
pub struct Drehzettel;

impl Plugin for Drehzettel {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "DrehzettelBundle",
            name: "Drehzettel",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        vec![(UPDATE_CHECK, true.into())]
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let mut classes = controller::classes(services);
        classes.push(api::class(services));
        classes
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_drehzettel",
            namespace: "DrehzettelBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn icons(&self) -> &'static [(&'static str, &'static str)] {
        &[(working_time::ICON, "fas fa-clapperboard")]
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(extension::RecordFields(Arc::clone(context)))]
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![
            command(command::SendMails)?,
            command(command::WriteSheet)?,
            command(command::ShowWeek)?,
        ])
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listener::register(services, dispatcher)
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&keeper::AmountKeeper]
    }

    /// `PermissionSectionSubscriber`.
    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("drehzettel.permission_section", "drehzettel")]
    }

    /// `SettingsSubscriber`.
    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let setting = Setting::new(UPDATE_CHECK, YES_NO_TYPE)
            .message("drehzettel.settings.update_check")
            .optional()
            .default(true)
            .option("help", "drehzettel.settings.update_check_help");
        sections.push(
            Section::new("drehzettel", vec![setting]).titled("drehzettel.permission_section"),
        );
        Ok(())
    }

    fn change_working_times(
        &self,
        database: &RequestDatabase,
        user: &User,
        year: &mut Year,
        _: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        working_time::change(database, user, year)
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        actions::change(buttons, actions)
    }

    /// `MenuSubscriber`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        let can = |permission| is_granted(permission, &Value::Null);
        if can(OWN)? && (can(MANAGE)? || has_engagement(&menu.database)?) {
            let icon = working_time::ICON;
            let page = "drehzettel_overview";
            menu.main
                .push(MenuItem::page(icon, "drehzettel.menu", page, icon));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        -10
    }

    /// `ThemeSubscriber`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Stylesheet => {
                let part = php_array!["kpu_part" => "css"];
                let html = page.render("@Drehzettel/_kit/assets.html.twig", part)?;
                Ok(html + include_str!("hidden.html"))
            }
            Place::Javascript => page.render(
                "@Drehzettel/theme/timesheet_form.html.twig",
                PhpArray::new(),
            ),
            _ => Ok(String::new()),
        }
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        records::changed(event)
    }
}
