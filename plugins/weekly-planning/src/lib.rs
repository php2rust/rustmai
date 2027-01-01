//! A port of [`WeeklyPlanningBundle`](https://github.com/moui/WeeklyPlanningBundle).
//!
//! The leads of teams plan the hours of each user for the projects of a week.
//! Two reports compare the plans with the capacity, the budgets and the
//! records.

mod assignments;
mod budget;
mod capacity;
mod command;
mod deviations;
mod form;
mod hours;
mod page;
mod plan;
mod planning;
mod records;
mod scope;
mod week;
mod widget;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::widget::Widget;
use kimai_rs::widget::dashboard::Usual;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::AddWidget;
use crate::widget::{ID, WeeklyPlanWidget};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right to plan, and the route of the plan.
pub(crate) const PERMISSION: &str = "weekly_planning";
pub(crate) const PLANNING: &str = PERMISSION;
/// The other routes.
pub(crate) const ASSIGNMENTS: &str = "weekly_planning_assignments";
pub(crate) const DEVIATIONS: &str = "weekly_planning_deviations";

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20261016000000",
    include_str!("../migrations/Version20261016000000.sql"),
)];

/// The plugin.
pub struct WeeklyPlanning;

impl Plugin for WeeklyPlanning {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WeeklyPlanningBundle",
            name: "Weekly planning",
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
        vec![
            planning::class(services),
            assignments::class(services),
            deviations::class(services),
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
            table: "bundle_migration_weekly_planning",
            namespace: "KimaiPlugin\\WeeklyPlanningBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(WeeklyPlanWidget)]
    }

    /// `onDashboard($event)`.
    fn change_dashboard(&self, _user: i64, boxes: &mut Usual) {
        boxes.add(ID, Some(6));
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(AddWidget)?])
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if !is_granted(PERMISSION, &Value::Null)? {
            return Ok(());
        }
        let mut section =
            MenuItem::group("weekly_planning_menu", "weekly_planning.menu", "calendar");
        for (route, label, icon) in [
            (PLANNING, "weekly_planning.title.planning", "calendar"),
            (ASSIGNMENTS, "weekly_planning.title.assignments", "list"),
            (DEVIATIONS, "weekly_planning.title.deviations", "reporting"),
        ] {
            section.add(MenuItem::page(route, label, route, icon));
        }
        menu.main.push(section);
        Ok(())
    }
}
