//! A port of [`ProjectContextReportBundle`](https://github.com/eudo1111/kimai-project-context-report).
//!
//! A report about one project: its data, its budget, and the work of a month
//! by activity and by user.

mod controller;
mod form;
mod matrix;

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
const REPORTS: [Report; 1] = [Report {
    route: "report_project_context",
    label: "report_project_context",
    icon: "project",
    domain: "reporting",
    permissions: &[("view_reporting", None)],
}];

/// The plugin.
pub struct ProjectContextReport;

impl Plugin for ProjectContextReport {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ProjectContextReportBundle",
            name: "Project Context Reports",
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

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ContextForm(Arc::clone(context)))]
    }
}
