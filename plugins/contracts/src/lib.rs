//! A port of [`ContractsBundle`](https://github.com/mranner/kimai-contracts).
//!
//! The recurring contracts of the customers, such as a hosting or a domain,
//! with the licences that they need. The list shows what comes due.

mod api;
mod controller;
mod entity;
mod form;
mod license_controller;
mod query;
mod repository;

use std::sync::Arc;

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;
use crate::entity::{CONTRACT, LICENSE};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

pub(crate) const VIEW: &str = "view_contracts";
pub(crate) const EDIT: &str = "edit_contracts";
pub(crate) const DELETE: &str = "delete_contracts";
pub(crate) const VIEW_LICENSES: &str = "view_contracts_licenses";
pub(crate) const EDIT_LICENSES: &str = "edit_contracts_licenses";
pub(crate) const DELETE_LICENSES: &str = "delete_contracts_licenses";

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20261227000000",
    include_str!("../migrations/Version20261227000000.sql"),
)];

/// `MenuSubscriber`: the two pages, if the user can open one.
fn menu(is_granted: Checker<'_, Error>) -> Result<Option<MenuItem>, Error> {
    if !is_granted("IS_AUTHENTICATED_REMEMBERED", &Value::Null)? {
        return Ok(None);
    }
    let mut menu = MenuItem::group("contracts", "contracts.title", "fas fa-file-signature");
    if is_granted(VIEW, &Value::Null)? {
        let icon = "fas fa-file-signature";
        let page = MenuItem::page("contracts_list", "contracts.title", ROUTE, icon);
        menu.add(page.with_child_routes(&["contracts_create", "contracts_edit"]));
    }
    if is_granted(VIEW_LICENSES, &Value::Null)? {
        let route = license_controller::ROUTE;
        let page = MenuItem::page(route, "contracts.licenses", route, "fas fa-key");
        menu.add(page.with_child_routes(&["contracts_licenses_create", "contracts_licenses_edit"]));
    }
    Ok(menu.has_children().then_some(menu))
}

/// `ContractSubscriber` and `LicenseSubscriber`: the buttons of one entity.
fn change_row(
    buttons: &Buttons<'_>,
    actions: &mut Actions,
    [name, class]: [&str; 2],
    [edit, edit_route]: [&str; 2],
    [delete, delete_route, event]: [&str; 3],
) -> Result<(), Error> {
    let entity = buttons
        .payload
        .get(&Key::from(name))
        .and_then(Value::as_object);
    let entity = entity.filter(|entity| entity.instance_of(class));
    let Some(id) = entity.map(id_of).transpose()?.flatten() else {
        return Ok(());
    };
    let context = buttons.context;
    if context.can(edit)? {
        let url = context.path(edit_route, php_array!["id" => id])?;
        actions.add("edit", context.edit(url));
    }
    if context.is_index() && context.can(delete)? {
        let url = context.path(delete_route, php_array!["id" => id])?;
        actions.add_confirmed_delete(url, event);
    }
    Ok(())
}

/// The plugin.
pub struct Contracts;

impl Plugin for Contracts {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ContractsBundle",
            name: "Contracts",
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
        let mut classes = vec![
            controller::class(services),
            license_controller::class(services),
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
            table: "bundle_migration_contracts",
            namespace: "KimaiPlugin\\ContractsBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Contracts", "_contracts")]
    }

    fn change_menu(
        &self,
        main: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        main.main.extend(menu(is_granted)?);
        Ok(())
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        match buttons.name {
            "contracts" => {
                if context.can(EDIT)? {
                    actions.add_create(context.path("contracts_create", PhpArray::new())?);
                }
                actions.add_quick_export(context.path("contracts_export", PhpArray::new())?);
            }
            "contracts_licenses" => {
                if context.can(EDIT_LICENSES)? {
                    let url = context.path("contracts_licenses_create", PhpArray::new())?;
                    actions.add_create(url);
                }
            }
            "contract" => change_row(
                buttons,
                actions,
                ["contract", CONTRACT],
                [EDIT, "contracts_edit"],
                [DELETE, "delete_contract", "kimai.contractDelete"],
            )?,
            "contracts_license" => change_row(
                buttons,
                actions,
                ["license", LICENSE],
                [EDIT_LICENSES, "contracts_licenses_edit"],
                [
                    DELETE_LICENSES,
                    "delete_contracts_license",
                    "kimai.contractLicenseDelete",
                ],
            )?,
            _ => {}
        }
        Ok(())
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all(context)
    }

    fn api_forms(&self) -> &'static [&'static str] {
        &[form::CONTRACT_API_FORM, form::LICENSE_API_FORM]
    }
}
