//! A port of [`AutomaticBreaksBundle`](https://github.com/pegelf/kimai-automatic-breaks).
//!
//! A record gets the break that the rules want when the user completes it. The
//! user can change the break after that.
//!
//! The PHP plugin tells other plugins about each break
//! (`AutomaticBreakAppliedEvent`). No plugin uses it, and the port does not
//! have it.

mod calculator;
mod controller;
mod engine;
mod form;
mod listener;
mod notice;
mod policy;

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::write;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::own_field::{self, Location, OwnField, Owner};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::timesheet::calculators::RecordCalculator;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::extension::core::types::{hidden_type, number_type};
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::calculator::{ADDED, BreakCalculator, NOTICE, ORIGINAL, REVIEW, STATUS};
use crate::controller::{PERMISSION, ROUTE};
use crate::form::{BreakHelp, RuleType, SettingsType};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The plugin.
pub struct AutomaticBreaks;

impl Plugin for AutomaticBreaks {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AutomaticBreaksBundle",
            name: "Automatic Breaks",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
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

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![
            Arc::new(RuleType),
            Arc::new(SettingsType(Arc::clone(context))),
        ]
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(BreakHelp(Arc::clone(context)))]
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&BreakCalculator]
    }

    /// `define($event)`: a form of a record keeps the notes of the plugin, but
    /// the user cannot change them.
    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        entity: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Timesheet {
            return Ok(Vec::new());
        }
        // Another way would mark the record as changed.
        for name in [ORIGINAL, ADDED, STATUS, REVIEW, NOTICE] {
            if let Some(field) = own_field::field(entity, name)? {
                write(&field, "type", hidden_type::CLASS.into())?;
                write(&field, "options", php_array!["disabled" => true].into())?;
            }
        }
        Ok(Vec::new())
    }

    /// `display($event)`.
    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Timesheet {
            return Ok(Vec::new());
        }
        Ok(vec![
            OwnField {
                label: Some("automatic_breaks.added".to_owned()),
                ..OwnField::new(ADDED, number_type::CLASS)
            },
            OwnField {
                label: Some("automatic_breaks.review".to_owned()),
                ..OwnField::new(REVIEW, YES_NO_TYPE)
            },
        ])
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let title = "automatic_breaks.title";
            let icon = "fas fa-mug-saucer";
            menu.system
                .add(MenuItem::page("automatic_breaks", title, ROUTE, icon));
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if place != Place::Javascript {
            return Ok(String::new());
        }
        let template = "@AutomaticBreaks/notification_script.html.twig";
        page.render(template, PhpArray::new())
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listener::register(services, dispatcher)
    }
}
