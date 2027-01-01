//! A port of [`CustomerPortalBundle`](https://github.com/Keleo/CustomerPortalBundle).
//!
//! A page for guests with the records and the budgets of a customer or of a
//! project. Its address has a secret key, and it can have a password.

mod entity;
mod form;
mod manage;
mod repository;
mod service;
mod time_record;
mod view;

use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, id_of, related};
use kimai_rs::doctrine::rows;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Changes, Migration, Migrations};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::Connection;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::entity::PORTAL;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

pub(crate) const PERMISSION: &str = "customer_portal";

/// The table of the plugin before it had this name.
const OLD_TABLE: &str = "kimai2_shared_project_timesheets";

static MIGRATIONS: [Migration; 3] = [
    Migration::new(
        "20240915125912",
        include_str!("../migrations/Version20240915125912.sql"),
    ),
    Migration::new("20240917151424", "").with_changes(copy_old_portals),
    Migration::new(
        "20240917151425",
        include_str!("../migrations/Version20240917151425.sql"),
    ),
];

/// `Version20240917151424`: the portals of the old table, if there is one.
fn copy_old_portals(connection: &Connection) -> Result<Changes, Thrown> {
    let sql = "SELECT 1 FROM information_schema.TABLES \
               WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?";
    let old = rows(connection, sql, &php_array![OLD_TABLE])?;
    let copy = include_str!("../migrations/Version20240917151424.sql").trim();
    Ok(Changes::new((!old.is_empty()).then_some(copy)))
}

/// The plugin.
pub struct CustomerPortal;

impl Plugin for CustomerPortal {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CustomerPortalBundle",
            name: "Customer Portal",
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
        vec![manage::class(services), view::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_customer_portal",
            namespace: "KimaiPlugin\\CustomerPortalBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all()
    }

    fn change_menu(
        &self,
        main: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let title = "shared_project_timesheets.title";
            let page = MenuItem::page(manage::ROUTE, title, manage::ROUTE, "fas fa-receipt");
            main.admin.add(page);
        }
        Ok(())
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        match buttons.name {
            "customer_portal" => {
                actions.add_create(context.path(manage::CREATE_ROUTE, PhpArray::new())?);
                for kind in ["project", "customer"] {
                    let create = php_array![
                        "url" => context.path(manage::CREATE_ROUTE, php_array!["type" => kind])?,
                        "class" => "action-create modal-ajax-form",
                        "title" => kind,
                    ];
                    actions.add_to_submenu("create", kind, create);
                }
            }
            "shared_project" => {
                let portal = buttons.payload.get(&Key::from("sharedProject"));
                let portal = portal.and_then(Value::as_object);
                let Some(portal) = portal.filter(|portal| portal.instance_of(PORTAL)) else {
                    return Ok(());
                };
                if id_of(portal)?.is_none() {
                    return Ok(());
                }
                let address = manage::address_of(portal)?;
                let update = context.path(manage::UPDATE_ROUTE, address.clone())?;
                actions.add("edit", context.edit(update));
                if let Some(customer) = related(portal, "customer")? {
                    let id = php_array!["id" => id(&customer)?];
                    let details = context.path("customer_details", id)?;
                    actions.add("customer", php_array!["url" => details]);
                } else if let Some(project) = related(portal, "project")? {
                    let id = php_array!["id" => id(&project)?];
                    let details = context.path("project_details", id)?;
                    actions.add("project", php_array!["url" => details]);
                }
                actions.add_confirmed_link(context.path(manage::REMOVE_ROUTE, address)?);
            }
            _ => {}
        }
        Ok(())
    }
}
