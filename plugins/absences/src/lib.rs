//! A port of [`AbsencesBundle`](https://github.com/moui/AbsencesBundle).
//!
//! The holidays of a company and the absences of each user. They change the
//! working times, and a report shows them.

mod absences;
mod command;
mod entitlements;
mod holidays;
mod model;
mod page;
mod people;
mod report;
mod store;
mod summary;
mod widget;
mod working_time;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::widget::Widget;
use kimai_rs::widget::dashboard::Usual;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::AddWidget;
use crate::widget::{AbsencesWidget, ID};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right to record the own absences.
pub(crate) const OWN: &str = "absences_own";
/// The right to record those of a team, and the route of the page.
pub(crate) const TEAM: &str = "absences_team";
/// The right to change the holidays and the days of vacation.
pub(crate) const ADMIN: &str = "absences_admin";
/// The other routes.
pub(crate) const MINE: &str = "absences_mine";
pub(crate) const HOLIDAYS: &str = "absences_holidays";
pub(crate) const ENTITLEMENTS: &str = "absences_entitlements";

/// `onReporting($event)`.
pub(crate) const REPORT: Report = Report {
    route: "absences_report",
    label: "absences.report.title",
    icon: "users",
    domain: "reporting",
    permissions: &[(TEAM, None)],
};

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20261016120000",
    include_str!("../migrations/Version20261016120000.sql"),
)];

/// The plugin.
pub struct Absences;

impl Plugin for Absences {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AbsencesBundle",
            name: "Absences and holidays",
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
            absences::class(services),
            holidays::class(services),
            entitlements::class(services),
            report::class(services),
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
            table: "bundle_migration_absences",
            namespace: "KimaiPlugin\\AbsencesBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &[REPORT]
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(AbsencesWidget)]
    }

    /// `onDashboard($event)`.
    fn change_dashboard(&self, _user: i64, boxes: &mut Usual) {
        boxes.add(ID, Some(6));
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(AddWidget)?])
    }

    fn change_working_times(
        &self,
        database: &RequestDatabase,
        user: &User,
        year: &mut Year,
        _until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        working_time::add(database, user, year)
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if !is_granted(OWN, &Value::Null)? {
            return Ok(());
        }
        let mut section = MenuItem::group("absences_menu", "absences.menu", "holiday");
        section.add(MenuItem::page(MINE, "absences.mine.title", MINE, "holiday"));
        if is_granted(TEAM, &Value::Null)? {
            section.add(MenuItem::page(TEAM, "absences.team.title", TEAM, "users"));
        }
        if is_granted(ADMIN, &Value::Null)? {
            let (label, icon) = ("absences.holidays.title", "public-holiday");
            section.add(MenuItem::page(HOLIDAYS, label, HOLIDAYS, icon));
            let (label, icon) = ("absences.entitlements.title", "calendar");
            section.add(MenuItem::page(ENTITLEMENTS, label, ENTITLEMENTS, icon));
        }
        menu.main.push(section);
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }
}
