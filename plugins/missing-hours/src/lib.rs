//! A port of [`MissingHoursBundle`](https://github.com/moui/MissingHoursBundle).
//!
//! It shows who worked less than the contract tells, in a report, in a box of
//! the dashboard and in mails.

mod command;
mod controller;
mod mail;
mod period;
mod row;
mod widget;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::widget::Widget;
use kimai_rs::widget::dashboard::Usual;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use twig::loader::CompiledEntry;

use crate::command::{AddWidget, Notify};
use crate::controller::NAME;
use crate::widget::{ID, MissingHoursWidget};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `onReporting($event)`.
const REPORTS: [Report; 1] = [Report {
    route: NAME,
    label: "missing_hours.report.title",
    icon: "users",
    domain: "reporting",
    permissions: &[(NAME, None)],
}];

/// The plugin.
pub struct MissingHours;

impl Plugin for MissingHours {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "MissingHoursBundle",
            name: "Missing Hours",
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

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(MissingHoursWidget)]
    }

    /// `onDashboard($event)`.
    fn change_dashboard(&self, _user: i64, boxes: &mut Usual) {
        boxes.add(ID, Some(5));
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(Notify)?, command(AddWidget)?])
    }
}
