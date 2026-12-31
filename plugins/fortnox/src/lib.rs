//! A port of [`FortnoxBundle`](https://github.com/happiness/FortnoxBundle).
//!
//! Copyright of the original: the authors of `FortnoxBundle` (happiness on
//! GitHub), AGPL-3.0-or-later.
//!
//! The time reports of the projects as PDF files, which a company adds to its
//! invoices in Fortnox. The original has a client for the API of Fortnox and an
//! event for more lines in a report, but nothing uses them, so they are not
//! here.

mod archive;
mod controller;
mod form;
mod report;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right for all pages.
pub(crate) const PERMISSION: &str = "fortnox_export";

/// The plugin.
pub struct Fortnox;

impl Plugin for Fortnox {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "FortnoxBundle",
            name: "FortnoxBundle",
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

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::ReportForm(Arc::clone(context)))]
    }

    /// `onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let page = MenuItem::page(
                PERMISSION,
                "fortnox.menu",
                controller::OVERVIEW,
                "fas fa-file-pdf",
            );
            menu.main.push(page);
        }
        Ok(())
    }
}
