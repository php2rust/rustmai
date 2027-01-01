//! `Controller/AssetController.php`: the script and the style of the plugin.

use std::sync::Arc;

use inline_edit::assets::{answer, version};
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::FILES;

const CLASS: &str = "KimaiPlugin\\ReportingGraphsBundle\\Controller\\AssetController";

/// `getAssetVersion()`: the address of the files has it.
pub(crate) fn asset_version() -> String {
    version(env!("CARGO_PKG_VERSION")).to_string()
}

/// `asset($request, $name)`.
fn asset(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let version = version(env!("CARGO_PKG_VERSION"));
    answer(request, FILES, arguments.get(1), version)
}

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let name = Parameter::new("name").typed("string");
    Class::new(CLASS).with_method(action(services, CLASS, "asset", vec![name], asset))
}
