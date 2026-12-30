//! `src/Controller/DoctorController.php`: the state of the system.
//!
//! The original shows the settings and the extensions of PHP, its cache, the
//! Composer packages and the log file. This page shows what this program has
//! in their place. The log goes to the standard output, so there is no file to
//! show or to delete.

use std::env::consts::{ARCH, OS};
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use toml_edit::{DocumentMut, Table};

use super::page_setup::PageSetup;
use super::{action, deny_access_unless_granted, render};
use crate::error::throwable;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\DoctorController";
/// The packages of the program, with their versions.
const PACKAGES: &str = include_str!("../../Cargo.lock");

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", Vec::new(), index))
        .with_method(action(
            services,
            CLASS,
            "deleteLogfileAction",
            Vec::new(),
            delete_log_file,
        ))
}

/// `getComposerPackages()`, for the packages of Cargo.
fn packages() -> Result<PhpArray, Throwable> {
    let content: DocumentMut = PACKAGES.parse().map_err(throwable)?;
    let mut packages = PhpArray::new();
    let tables = content
        .get("package")
        .and_then(|item| item.as_array_of_tables());
    for package in tables.into_iter().flatten() {
        let text = |name: &str| Table::get(package, name).and_then(|item| item.as_str());
        let (Some(name), Some(version)) = (text("name"), text("version")) else {
            continue;
        };
        // Two versions of a package can be in one program.
        let versions = match packages.get(&Key::from(name)) {
            Some(Value::String(known)) => format!("{}, {version}", known.to_string_lossy()),
            _ => version.to_owned(),
        };
        packages.insert(name, Value::from(versions.as_str()));
    }
    Ok(packages)
}

/// The settings that an administrator can forget. Their values can be
/// secret, so the page tells only if they are there.
fn settings(services: &Services) -> PhpArray {
    let config = services.config();
    php_array![
        "STATIC_DIR" => config.static_dir.is_dir(),
        "MAILER_URL" => config.has_mailer(),
        "MAILER_FROM" => !config.mailer_from.is_empty(),
        "TRUSTED_HOSTS" => !config.trusted_hosts.is_empty(),
    ]
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "system_information")?;
    let rows = services
        .database
        .rows("SELECT VERSION() AS version", &PhpArray::new())
        .map_err(throwable)?;
    let database = rows.first().and_then(|row| row.get(&Key::from("version")));
    let info = php_array![
        "Version" => env!("CARGO_PKG_VERSION"),
        "System" => format!("{OS} ({ARCH})"),
        "Database" => database.cloned().unwrap_or(Value::Null),
    ];
    let parameters = php_array![
        "page_setup" => PageSetup::new("Doctor").with_help("doctor.html").value(),
        "settings" => settings(services),
        "info" => info,
        "packages" => packages()?,
    ];
    render(services, request, "doctor/index.html.twig", parameters)
}

/// `deleteLogfileAction()`.
fn delete_log_file(
    _: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let arguments = HttpArgs::message("There is no log file");
    Err(throwable(HttpException::not_found(arguments)))
}
