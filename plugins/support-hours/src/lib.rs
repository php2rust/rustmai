//! A port of [`SupportHoursBundle`](https://github.com/moui/SupportHoursBundle).
//!
//! The support hours of each customer, as a page, as a workbook and by mail.
//!
//! In a workbook a text of a person always stays a text. The original makes a
//! formula of a description that starts with `=`.

mod command;
mod controller;
mod period;
mod report;
mod settings;
mod workbook;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right for the report, and its route.
pub(crate) const REPORT: &str = "support_hours_report";
/// The right for the settings, and their route.
pub(crate) const SETTINGS: &str = "support_hours_settings";

/// `onReporting($event)`.
const REPORTS: [Report; 1] = [Report {
    route: REPORT,
    label: "support_hours.title",
    icon: "customer",
    domain: "reporting",
    permissions: &[(REPORT, None)],
}];

/// The plugin.
pub struct SupportHours;

impl Plugin for SupportHours {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SupportHoursBundle",
            name: "Support Hours",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        let names = [
            settings::RECIPIENTS,
            settings::PROJECT_NAMES,
            settings::PROJECT_IDS,
            settings::CUSTOMER_IDS,
        ];
        names.map(|name| (name, "".into())).into()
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Export)?])
    }

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }
}
