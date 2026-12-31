//! A port of [`EasyBackupBundle`](https://github.com/mxgross/EasyBackupBundle).
//!
//! Makes a ZIP file with the database and the files of the program, and can
//! bring them back.

mod backup;
mod command;
mod controller;
mod program;
mod restore;
mod settings;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const PERMISSION: &str = "easy_backup";
const ROUTE: &str = "easy_backup";

/// The plugin.
pub struct EasyBackup;

impl Plugin for EasyBackup {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "EasyBackupBundle",
            name: "EasyBackup",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        settings::usual()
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Create)?])
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section()?);
        Ok(())
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let page = MenuItem::page(ROUTE, "EasyBackup", ROUTE, "fas fa-hdd");
            menu.system.add(page);
        }
        Ok(())
    }
}
