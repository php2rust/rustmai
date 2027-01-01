//! A port of [`ApprovalBundle`](https://github.com/KatjaGlassConsulting/ApprovalBundle).

mod api;
mod approval;
mod breaks;
mod command;
mod controller;
mod form;
mod lockdown;
mod mail;
mod people;
mod report;
mod settings;
mod status;
mod week;
mod work;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::Reminder;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The user sees and approves the weeks of all users.
pub(crate) const VIEW_ALL: &str = "view_all_approval";
/// The user sees and approves the weeks of the teams that they lead.
pub(crate) const VIEW_TEAM: &str = "view_team_approval";
/// The page with one week.
pub(crate) const ROUTE: &str = "approval_bundle_report";

static MIGRATIONS: [Migration; 9] = [
    Migration::new(
        "20220208134542",
        include_str!("../migrations/Version20220208134542.sql"),
    ),
    Migration::new(
        "20220210154511",
        include_str!("../migrations/Version20220210154511.sql"),
    ),
    Migration::new(
        "20220303101010",
        include_str!("../migrations/Version20220303101010.sql"),
    ),
    Migration::new(
        "20220303134149",
        include_str!("../migrations/Version20220303134149.sql"),
    ),
    Migration::new(
        "20220307092555",
        include_str!("../migrations/Version20220307092555.sql"),
    ),
    Migration::new(
        "20220318122512",
        include_str!("../migrations/Version20220318122512.sql"),
    ),
    Migration::new(
        "20221118162725",
        include_str!("../migrations/Version20221118162725.sql"),
    ),
    Migration::new(
        "20231016134127",
        include_str!("../migrations/Version20231016134127.sql"),
    ),
    Migration::new(
        "20240828161654",
        include_str!("../migrations/Version20240828161654.sql"),
    ),
];

/// The plugin.
pub struct Approval;

impl Plugin for Approval {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ApprovalBundle",
            name: "Timesheet approvals",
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
        let pages = controller::classes(services).into_iter();
        pages.chain(api::classes(services)).collect()
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_approval",
            namespace: "ApprovalBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![
            command(Reminder::Administrators)?,
            command(Reminder::Teamleads)?,
            command(Reminder::Users)?,
        ])
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(&self, menu: &mut MainMenu, _: Checker<'_, Error>) -> Result<(), Error> {
        let (title, icon) = ("title.approval_bundle", "fas fa-thumbs-up");
        let page = MenuItem::page("approvalBundle", title, ROUTE, icon);
        menu.main.push(page);
        Ok(())
    }
}
