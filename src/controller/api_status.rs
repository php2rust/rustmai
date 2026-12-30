//! `src/API/StatusController.php` and `src/API/ConfigurationController.php`:
//! the version, the plugins and some settings.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{Body, action, deny_access_unless_granted};
use crate::api::response;
use crate::constants::{COPYRIGHT, VERSION, VERSION_ID};
use crate::plugin::PLUGINS;
use crate::services::Services;

const STATUS: &str = "App\\API\\StatusController";
const CONFIGURATION: &str = "App\\API\\ConfigurationController";

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let action = |class, name, body: Body| action(services, class, name, vec![], body);
    let status = Class::new(STATUS)
        .with_method(action(STATUS, "pingAction", ping))
        .with_method(action(STATUS, "versionAction", version))
        .with_method(action(STATUS, "pluginAction", plugins));
    let configuration = Class::new(CONFIGURATION)
        .with_method(action(CONFIGURATION, "timesheetConfigAction", timesheet))
        .with_method(action(CONFIGURATION, "colorConfigAction", colors));
    [status, configuration]
}

/// Answers a client that can use the API.
fn answer(services: &Services, value: PhpArray) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    response(&Value::Array(value))
}

/// `pingAction()`.
fn ping(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    answer(services, php_array!["message" => "pong"])
}

/// `versionAction()`. The version is that of Kimai, whose API this is. The
/// name is that of this program.
fn version(
    services: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let version = php_array![
        "version" => VERSION,
        "versionId" => VERSION_ID,
        "copyright" => COPYRIGHT,
    ];
    answer(services, version)
}

/// `pluginAction()`.
fn plugins(
    services: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let plugins = PLUGINS.iter().map(|plugin| {
        let plugin = php_array!["name" => plugin.id, "version" => plugin.version];
        Value::Array(plugin)
    });
    answer(services, PhpArray::list(plugins))
}

/// `timesheetConfigAction()`.
fn timesheet(
    services: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let find = |name| services.configuration.find(name);
    let text = |name| {
        let text = find(name).to_php_string();
        text.map_or_else(|| Value::from(""), Value::String)
    };
    let mode = match find("timesheet.mode") {
        Value::Null => Value::from("default"),
        _ => text("timesheet.mode"),
    };
    let settings = php_array![
        "trackingMode" => mode,
        "defaultBeginTime" => text("timesheet.default_begin"),
        "activeEntriesHardLimit" => to_int(&find("timesheet.active_entries.hard_limit")),
        "isAllowFutureTimes" => find("timesheet.rules.allow_future_times").is_truthy(),
        "isAllowOverlapping" => find("timesheet.rules.allow_overlapping_records").is_truthy(),
    ];
    answer(services, settings)
}

/// `colorConfigAction()`.
fn colors(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    let colors = services.configuration.theme_colors().into_iter();
    let colors = colors.map(|(name, color)| (Key::from(name), Value::from(color)));
    answer(services, colors.collect())
}
