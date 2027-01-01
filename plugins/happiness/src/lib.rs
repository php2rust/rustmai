//! A port of [`HappinessBundle`](https://github.com/happiness/HappinessBundle).
//!
//! It makes the description of a record mandatory, shows the time of each day
//! in the list of the records, and has two reports. A project can have hours
//! that the customer pays for each month: the plugin shows what is left of
//! them, and books the hours for the planning.

mod active_projects;
mod balance;
mod booking;
mod command;
mod extension;
mod fields;
mod form;
mod functions;
mod month;
mod page;
mod report;
mod retainer_balance;
mod settings;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::own_field::{FieldContext, OwnField, Owner};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::settings::Settings;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The characters that `trim()` removes.
const SPACES: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
/// The domain of the texts.
const DOMAIN: &str = "happiness";
/// The right for the reports.
const REPORTING: &str = "view_reporting";
/// The role for the hours of the projects.
const ADMIN: &str = "ROLE_ADMIN";
/// The route of the list with the hours.
const BALANCE: &str = "happiness_retainer_balance";
const BALANCE_OF_PROJECT: &str = "happiness_retainer_balance_project";

const REPORTS: [Report; 2] = [
    Report {
        route: "happiness_report",
        label: "report_happiness",
        icon: "fas fa-smile",
        domain: DOMAIN,
        permissions: &[(REPORTING, None)],
    },
    Report {
        route: "happiness_active_projects",
        label: "report_active_projects",
        icon: "fas fa-list-check",
        domain: DOMAIN,
        permissions: &[(REPORTING, None)],
    },
];

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20261005000000",
    include_str!("../migrations/Version20261005000000.sql"),
)];

/// The plugin.
pub struct Happiness;

impl Plugin for Happiness {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "HappinessBundle",
            name: "HappinessBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        settings::defaults()
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![
            active_projects::class(services),
            report::class(services),
            retainer_balance::class(services),
        ]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_happiness",
            namespace: "KimaiPlugin\\HappinessBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Book)?])
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section()?);
        Ok(())
    }

    fn own_fields(
        &self,
        context: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Project {
            return Ok(Vec::new());
        }
        fields::of_project(Settings(context.configuration)).map_err(kimai_rs::mail::exception)
    }

    fn own_fields_priority(&self) -> i32 {
        190
    }

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }

    /// `onSummary($event)` of `FortnoxTimeReportSubscriber`: a balance is for a
    /// month, so a report for another period has none.
    fn time_report_lines(
        &self,
        database: &RequestDatabase,
        project: &Object,
        (begin, end): (&DateTimeImmutable, &DateTimeImmutable),
    ) -> Result<Vec<String>, Thrown> {
        let month = page::month_of(begin)?;
        if month != page::month_of(end)? || !balance::is_retainer(project)? {
            return Ok(Vec::new());
        }
        let months = balance::months(database, project, month)?;
        let text = balance::report_text(project)?;
        Ok(months
            .last()
            .map_or_else(Vec::new, |month| month.lines(&text)))
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(ADMIN, &Value::Null)? {
            let label = "happiness.retainer_balance.title";
            let page = MenuItem::page(BALANCE, label, BALANCE, "fas fa-hourglass-half");
            let page = page.with_domain(DOMAIN);
            menu.admin
                .add(page.with_child_routes(&[BALANCE_OF_PROJECT]));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    /// `onJavascript($event)`: the fields for the hours are only there when the
    /// box is checked.
    fn content(&self, place: Place, _: &PageView<'_>) -> Result<String, Error> {
        Ok(if place == Place::Javascript {
            format!("<script>\n{}</script>", include_str!("retainer.js"))
        } else {
            String::new()
        })
    }

    fn content_priority(&self) -> i32 {
        100
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ReportForm(Arc::clone(context)))]
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![
            Arc::new(extension::RequiredDescription),
            Arc::new(extension::DayOfRecord(Arc::clone(context))),
        ]
    }
}
