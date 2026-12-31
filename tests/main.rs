//! The tests of the application, with answers that Kimai gave
//! (`tests/recorded/record.php`).

mod activity_list;
mod api;
mod command;
mod configuration;
mod customer_list;
mod entities;
mod exports;
mod formats;
mod invoices;
mod ldap;
mod locales;
mod migrations;
mod pdf;
mod project_list;
mod qr_code;
mod queries;
mod quick_entry;
mod roles;
mod routing;
mod saml;
mod settings;
mod statistic;
mod tag_list;
mod team;
mod team_list;
mod timesheet_list;
mod timesheet_values;
mod totp;
mod trusted_hosts;
mod users;
mod view;
mod widgets;

use std::sync::LazyLock;

use serde_json::Value as Json;

/// What Kimai answered.
static RECORDED: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/kimai.json")).unwrap());

/// The mapping and the queries of Kimai (`record_entities.php`).
static ENTITIES: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/entities.json")).unwrap());

/// Which requests use the firewall of the API (`record_api.php`).
static API: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/api.json")).unwrap());

/// The cells and the names of exported files (`record_exports.php`).
static EXPORTS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/exports.json")).unwrap());

/// The definitions of the commands, and what the migrations make
/// (`record_commands.php`).
static COMMANDS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/commands.json")).unwrap());

/// The database of the tests, which no test connects to.
const DATABASE_URL: &str = "mysql://user:password@localhost/kimai?serverVersion=8.0.36";
