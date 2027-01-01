//! A port of [`ManagementReportsBundle`](https://github.com/moui/ManagementReportsBundle).
//!
//! Three reports: a summary of the hours with charts and rankings, the work
//! contracts, and the customers without new records.

mod admin;
mod contracts;
mod entries;
mod inactive;
mod report;
mod summary;
mod text;

use std::sync::Arc;

use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right for the summary.
pub(crate) const SUMMARY: &str = "management_reports";
/// The right for the reports about the whole company.
pub(crate) const ADMIN: &str = "management_reports_admin";

/// `onReporting($event)`.
const REPORTS: [Report; 3] = [
    Report {
        route: "management_reports_summary",
        label: "management_reports.summary.title",
        icon: "reporting",
        domain: "reporting",
        permissions: &[(SUMMARY, None)],
    },
    Report {
        route: "management_reports_contracts",
        label: "management_reports.contracts.title",
        icon: "users",
        domain: "reporting",
        permissions: &[(ADMIN, None)],
    },
    Report {
        route: "management_reports_inactive_customers",
        label: "management_reports.inactive_customers.title",
        icon: "customer",
        domain: "reporting",
        permissions: &[(ADMIN, None)],
    },
];

/// The plugin.
pub struct ManagementReports;

impl Plugin for ManagementReports {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ManagementReportsBundle",
            name: "Management Reports",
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
        vec![admin::class(services), summary::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }
}
