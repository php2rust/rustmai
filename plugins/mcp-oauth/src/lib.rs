//! A port of [`McpBundle`](https://github.com/simone-gasparini/KimaiMcpBundle).
//!
//! An agent can use Kimai through the Model Context Protocol. It gets its
//! access with `OAuth2`, and a log shows each call.
//!
//! Differences from the original:
//!
//! - The original answers each request of an agent with a session cookie that
//!   is signed in as the user. With it, a token for the tools opens all pages,
//!   also after its end. This program makes no such session.
//! - The links that sort the log answer with an error in the original, as long
//!   as the address does not have all fields of the search form. Here the
//!   missing fields keep their first values.
//! - The original has an own log file (`MCP_OAUTH_LOG_*`). This program writes
//!   these events to its usual log.

mod admin;
mod audit;
mod audit_page;
mod bearer;
mod commands;
mod crypt;
mod entity;
mod filter;
mod keys;
mod oauth;
mod rpc;
mod settings;
mod store;
mod tools;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::event_subscriber::listen;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::commands::{CreateClient, GenerateKeys, PurgeLog};
use crate::filter::SearchForm;

kimai_rs::plugin_templates!();

static MIGRATIONS: [Migration; 3] = [
    Migration::new(
        "20260309180000",
        include_str!("../migrations/Version20260309180000.sql"),
    ),
    Migration::new(
        "20260515190000",
        include_str!("../migrations/Version20260515190000.sql"),
    ),
    Migration::new(
        "20260515200000",
        include_str!("../migrations/Version20260515200000.sql"),
    ),
];

/// The pages that belong to the menu entry of the clients.
const CONSOLE_PAGES: &[&str] = &[
    "mcp_admin_grants",
    "mcp_admin_client_create",
    "mcp_admin_client_update",
    "mcp_admin_client_rotate_secret",
    "mcp_admin_client_revoke",
    "mcp_admin_client_delete",
    "mcp_admin_code_revoke",
    "mcp_admin_refresh_revoke",
    "mcp_admin_access_revoke",
];
/// The pages that belong to the menu entry of the log.
const LOG_PAGES: &[&str] = &["mcp_admin_audit_show", "mcp_admin_audit_purge"];

/// The plugin.
pub struct Mcp;

impl Plugin for Mcp {
    fn metadata(&self) -> Metadata {
        Metadata {
            // The original has the id "McpBundle", as another plugin.
            id: "McpOAuthBundle",
            name: "Kimai MCP",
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
            admin::class(services),
            audit_page::class(services),
            oauth::controller::class(services),
            rpc::class(services),
        ]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "migration_versions_mcpbundle",
            namespace: "KimaiPlugin\\McpBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(SearchForm(Arc::clone(context)))]
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![
            command(CreateClient)?,
            command(GenerateKeys)?,
            command(PurgeLog)?,
        ])
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section()?);
        Ok(())
    }

    /// `onMainMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(admin::PERMISSION, &Value::Null)? {
            let (title, route) = ("OAuth2 Console", admin::CONSOLE);
            let item = MenuItem::page("mcp_console", title, route, "permissions");
            menu.system.add(item.with_child_routes(CONSOLE_PAGES));
        }
        if is_granted(audit_page::PERMISSION, &Value::Null)? {
            let (title, route) = ("MCP Audit Logs", audit_page::INDEX);
            let item = MenuItem::page("mcp_audit", title, route, "list");
            menu.system.add(item.with_child_routes(LOG_PAGES));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        100
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        let (name, priority) = (KernelEvents::REQUEST, bearer::PRIORITY);
        listen(services, dispatcher, name, priority, bearer::on_request)
    }
}
