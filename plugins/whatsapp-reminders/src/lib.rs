//! A port of [`WhatsappRemindersBundle`](https://github.com/arabybot/WhatsappRemindersBundle).
//!
//! Reminds people on `WhatsApp` of a timer that runs too long, and of a working
//! day without recorded time. Run the command `kimai:whatsapp:remind` every
//! few minutes.

mod command;
mod memory;
mod number;
mod preferences;
mod reminders;
mod sender;
mod settings;
mod work_days;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::FormContext;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::exception::Error;

kimai_rs::plugin_translations!();

/// The plugin.
pub struct WhatsappReminders;

impl Plugin for WhatsappReminders {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WhatsappRemindersBundle",
            name: "WhatsApp Reminders",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        settings::defaults()
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Remind)?])
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        sections.push(settings::section()?);
        Ok(())
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        preferences::NAMES
            .map(|name| (name, Some(String::new())))
            .into()
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(preferences::fields())
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(settings::SecretType)]
    }
}
