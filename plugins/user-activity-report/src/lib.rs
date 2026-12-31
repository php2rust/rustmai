//! A port of [`UserActivityReportBundle`](https://github.com/eudo1111/kimai-user-activity-report).
//!
//! Two reports about the work of all users in a month, with one column for each
//! activity, or for each name of an activity.

mod controller;
mod form;
mod totals;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `onReporting($event)`.
const REPORTS: [Report; 2] = [
    Report {
        route: "report_customer_monthly_activity",
        label: "report_user_monthly_activity",
        icon: "users",
        domain: "reporting",
        permissions: &[("view_other_reporting", None)],
    },
    Report {
        route: "report_customer_monthly_activity_grouped",
        label: "report_user_monthly_activity_grouped",
        icon: "users",
        domain: "reporting",
        permissions: &[("view_other_reporting", None)],
    },
];

/// The plugin.
pub struct UserActivityReport;

impl Plugin for UserActivityReport {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "UserActivityReportBundle",
            name: "User Activity Reports",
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

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ReportForm)]
    }
}
