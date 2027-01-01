//! `AssetController.php`: the script and the style for the lists.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::error::throwable;
use kimai_rs::plugin::PublicFile;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_http_kernel::session_listener::NO_AUTO_CACHE_CONTROL_HEADER;

use crate::FILES;

const CLASS: &str = "KimaiPlugin\\InlineTimesheetEditBundle\\Controller\\AssetController";
/// The seconds that a browser keeps a file.
const MAX_AGE: i64 = 86400;

/// `getAssetVersion()`: the address of the files has this number, so that a
/// browser loads them again after an update. The original has the time of the
/// newest file.
#[must_use]
pub fn version(package: &str) -> i64 {
    let parts = package.split('.');
    parts.fold(0, |all, part| all * 1000 + to_int(&part.into()))
}

/// The type of a file by its name.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.') {
        Some((_, "css")) => "text/css",
        _ => "text/javascript",
    }
}

/// The answer with one of the files. A browser keeps it, and asks later if it
/// changed.
///
/// # Errors
///
/// No file has this name.
pub fn answer(
    request: &RequestHandle,
    files: &[PublicFile],
    name: Option<&Value>,
    version: i64,
) -> Result<Response, Throwable> {
    let name = name.and_then(Value::to_php_string).unwrap_or_default();
    let mut files = files.iter();
    let Some((name, content)) = files.find(|(file, _)| *file == name.to_string_lossy()) else {
        return Err(throwable(HttpException::not_found(HttpArgs::default())));
    };
    let headers = [
        ("Content-Type", content_type(name)),
        // The listener of the session leaves the header of the response.
        (NO_AUTO_CACHE_CONTROL_HEADER, "true"),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    let mut response = Response::new(Some(*content), 200, headers).map_err(throwable)?;
    let version = version.to_string();
    response
        .set_etag(Some(version.as_bytes()), false)
        .and_then(Response::set_private)
        .and_then(|response| response.set_max_age(MAX_AGE))
        .map_err(throwable)?;
    let is_same = request.with_mut(|request| response.is_not_modified(request));
    is_same.map_err(throwable)?;
    Ok(response)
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
