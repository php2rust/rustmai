//! A port of [`WorkingTimeLockBundle`](https://github.com/moui/WorkingTimeLockBundle).
//!
//! An administrator approves the completed months of a user, so that a new
//! contract does not change the working times of the past.

mod command;
mod controller;
mod lock;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::{LockMonths, UnlockMonths};
use crate::controller::NAME;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The plugin.
pub struct WorkingTimeLock;

impl Plugin for WorkingTimeLock {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WorkingTimeLockBundle",
            name: "Working Time Lock",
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(LockMonths)?, command(UnlockMonths)?])
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(NAME, &Value::Null)? {
            let page = MenuItem::page(NAME, "working_time_lock.title", NAME, "contract");
            menu.admin.add(page);
        }
        Ok(())
    }
}
