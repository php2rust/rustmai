//! A port of [`ClientReportBundle`](https://github.com/websystemspl/kimai-client-report).
//!
//! A team leader makes a link to a report about a project or a customer, and
//! the client opens it without an account. The work report shows who worked on
//! what, as a page, a PDF and an answer of the API.

mod api;
mod branding;
mod entity;
mod export_page;
mod form;
mod labels;
mod manage;
mod manager;
mod notifier;
mod numbers;
mod report;
mod repository;
mod request;
mod share;
mod visit;
mod work;
mod work_page;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, OwnPart, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 3] = [
    Migration::new(
        "20260830100000",
        include_str!("../migrations/Version20260830100000.sql"),
    ),
    Migration::new(
        "20260830140000",
        include_str!("../migrations/Version20260830140000.sql"),
    ),
    Migration::new(
        "20261001100000",
        include_str!("../migrations/Version20261001100000.sql"),
    ),
];

/// The messages of the plugin.
const DOMAIN: &str = "client_report";
/// Who can see the work report.
const VIEW: &str = "view_reporting";
/// Who can make a link for a client.
const TEAMLEAD: &str = "ROLE_TEAMLEAD";

/// The plugin.
pub struct ClientReport;

impl Plugin for ClientReport {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ClientReportBundle",
            name: "ClientReport",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn own_part(&self) -> Option<OwnPart> {
        Some(OwnPart {
            name: branding::PART,
            check: branding::check,
        })
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let mut classes = vec![
            share::class(services),
            manage::class(services),
            work_page::class(services),
        ];
        classes.extend(api::classes(services));
        classes
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_client_report",
            namespace: "KimaiPlugin\\ClientReportBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ReportForm(Arc::clone(context)))]
    }

    /// `MenuSubscriber::onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        let mut pages = Vec::new();
        if is_granted(VIEW, &Value::Null)? {
            let route = work_page::ROUTE;
            let page = MenuItem::page(route, "menu.work_report", route, "reporting");
            pages.push(page.with_child_routes(&["work_report_pdf"]));
        }
        if is_granted(TEAMLEAD, &Value::Null)? {
            let page = MenuItem::page("client_report", "menu.title", manage::ROUTE, "export");
            pages.push(page.with_child_routes(&[manage::CREATE_ROUTE]));
        }
        let pages = pages.into_iter().map(|page| page.with_domain(DOMAIN));
        match menu.item("reporting") {
            Some(reporting) => pages.for_each(|page| reporting.add(page)),
            None => menu.main.extend(pages),
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if place == Place::ContentStart {
            export_page::button(page)
        } else {
            Ok(String::new())
        }
    }
}
