//! `Controller/AdminController.php` and `Service/ConfigurationService.php`.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, flash, redirect_to_route, render};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::error::throwable;
use kimai_rs::repository::configuration;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

const CLASS: &str = "KimaiPlugin\\AIBundle\\Controller\\AdminController";
pub(crate) const ROUTE: &str = "ai_admin";
const KEY: &str = "ai.openai_api_key";
/// What the page shows in place of the first letters of the key.
const MASK: &str = "****";
/// How many letters of the key the page shows.
const SHOWN: usize = 4;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "indexAction", vec![], index))
}

/// `getApiKey()`, if it is not empty for PHP.
pub(crate) fn api_key(database: &RequestDatabase) -> Result<Option<String>, Thrown> {
    let sql = "SELECT value FROM kimai2_configuration WHERE name = ?";
    let rows = database.rows(sql, &php_array![KEY])?;
    let value = rows.first().and_then(|row| row.values().next());
    let value = value.filter(|value| value.is_truthy());
    Ok(value
        .and_then(Value::to_php_string)
        .map(|key| key.to_string_lossy().into_owned()))
}

/// `indexAction($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "system_configuration")?;
    let is_post = request.with_mut(|request| request.is_method("POST"));
    if is_post.map_err(throwable)? {
        return save(services, request);
    }
    let key = api_key(&services.database).map_err(throwable)?;
    let shown = key.as_ref().map(|key| {
        let start = key.char_indices().rev().nth(SHOWN - 1);
        let end = key.get(start.map_or(0, |(start, _)| start)..);
        format!("{MASK}{}", end.unwrap_or_default())
    });
    let parameters = php_array![
        "api_key" => shown.unwrap_or_default(),
        "has_key" => key.is_some(),
        "ai_assets" => "@AI/ai-assets.html.twig",
    ];
    render(
        services,
        request,
        "@AI/admin/settings.html.twig",
        parameters,
    )
}

fn save(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let key = request.with(|request| request.request().get_string("ai_api_key", ""));
    let key = key.map_err(throwable)?.to_string_lossy().into_owned();
    if matches!(key.as_str(), "" | "0") || key.starts_with(MASK) {
        flash(request, "warning", "No API key provided or key was masked")?;
    } else {
        let manager = services.database.manager().map_err(throwable)?;
        configuration::save(manager, &[(KEY, key.into())]).map_err(throwable)?;
        flash(request, "success", "AI settings saved successfully!")?;
    }
    redirect_to_route(services, request, ROUTE)
}
