//! A port of [`CompactWeekBundle`](https://github.com/cloudchristoph/kimai-plugin-compact-week-report).
//!
//! A report of the week of a user with one line for each project. The times can
//! be rounded, so that they are easy to copy to another program.

mod controller;

use std::sync::Arc;

use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `onReporting($event)`.
const REPORTS: [Report; 1] = [Report {
    route: "report_compact_week",
    label: "report_compact_week",
    icon: "user",
    domain: "reporting",
    permissions: &[("view_reporting", None), ("report:user", None)],
}];

/// The plugin.
pub struct CompactWeek;

impl Plugin for CompactWeek {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CompactWeekBundle",
            name: "Compact week report",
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

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }
}
