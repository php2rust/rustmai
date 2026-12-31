//! A port of [`RunningBalanceBundle`](https://github.com/Benimautner/RunningBalanceBundle).
//!
//! A report about a project with a budget of hours for each month: the time that
//! is left, or that is too much, after each month or day.
//!
//! The PHP plugin has an error if a project without a start is shown by day; this
//! port shows an empty chart. The page also needs the right to see reports, which
//! the PHP plugin checks only for the menu.

mod balance;
mod controller;
mod form;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();

/// `onReporting($event)`.
const REPORTS: [Report; 1] = [Report {
    route: "runningbalance_report",
    label: "Running Balance report",
    icon: "fas fa-chart-simple",
    domain: "reporting",
    permissions: &[(controller::PERMISSION, None)],
}];

/// The plugin.
pub struct RunningBalance;

impl Plugin for RunningBalance {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "RunningBalanceBundle",
            name: "RunningBalance",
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

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ReportForm(Arc::clone(context)))]
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }
}
