//! `EventSubscriber/McpBearerAuthenticationSubscriber.php`: signs the user of
//! an access token in, only for a request to the MCP server.
//!
//! The original also stores this sign-in in a new session, so that its answer
//! has a cookie that opens all pages as the user, also after the end of the
//! token. This program does not store it.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::error::throwable;
use kimai_rs::security::provider::UserChecker;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::response_handle;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::authentication::token::{TokenInterface as _, UsernamePasswordToken};
use symfony_security_core::user::UserRef;
use symfony_security_core::user::user_checker_interface::UserCheckerInterface as _;
use symfony_security_core::user::user_interface::UserInterface as _;

use crate::entity::is_later;
use crate::oauth::trim;
use crate::store;

/// The listener runs after the router and before the firewall.
pub(crate) const PRIORITY: i64 = 7;
const PATH: &str = "/mcp";
const SCHEME: &str = "Bearer ";
const PERMISSION: &str = "mcp_access";
/// The attribute of the request with the access token.
pub(crate) const TOKEN: &str = "_mcp_validated_access_token";
/// With this attribute, the firewall writes the sign-in to the session.
const STORES_SESSION: &str = "_security_firewall_run";

fn answer(
    error: &str,
    text: &str,
    status: i64,
    headers: &[(&str, &str)],
) -> Result<Response, Throwable> {
    let data = php_array!["error" => error, "error_description" => text];
    let headers = headers
        .iter()
        .copied()
        .chain([("Cache-Control", "no-store")]);
    let response = JsonResponse::new(data.into(), status, headers, false);
    Ok(response.map_err(throwable)?.into())
}

/// The answer to a request that is not `POST`.
pub(crate) fn only_post() -> Result<Response, Throwable> {
    let text = "MCP endpoint only accepts POST requests.";
    answer("method_not_allowed", text, 405, &[("Allow", "POST")])
}

fn unauthorized(text: &str) -> Result<Response, Throwable> {
    let headers = [
        ("Pragma", "no-cache"),
        ("WWW-Authenticate", "Bearer realm=\"kimai-mcp\""),
    ];
    answer("unauthorized", text, 401, &headers)
}

/// `extractBearerToken($request)`.
fn bearer_token(request: &RequestHandle) -> Option<String> {
    let header = request.with(|request| request.headers().get("Authorization", None))?;
    let header = header.to_string_lossy();
    let (scheme, token) = header.split_at_checked(SCHEME.len())?;
    let token = trim(token);
    (scheme.eq_ignore_ascii_case(SCHEME) && !token.is_empty()).then(|| token.to_owned())
}

/// `onKernelRequest($event)`.
pub(crate) fn on_request(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    let request = event.get_request().clone();
    let path = request
        .with_mut(Request::get_path_info)
        .map_err(throwable)?;
    if !event.is_main_request() || path.to_string_lossy().trim_end_matches('/') != PATH {
        return Ok(());
    }
    request.with_mut(|request| {
        request.set_request_format(Some("json".into()));
        request.attributes_mut().set("_format", "json".into());
    });
    if let Some(response) = sign_in(services, &request)? {
        event.set_response(response_handle(response));
    }
    Ok(())
}

/// Signs the user in, or gives the answer that refuses the request.
fn sign_in(services: &Services, request: &RequestHandle) -> Result<Option<Response>, Throwable> {
    let method = request.with_mut(Request::get_method).map_err(throwable)?;
    if method.as_bytes() != b"POST" {
        return only_post().map(Some);
    }
    let Some(token) = bearer_token(request) else {
        return unauthorized("Missing bearer token").map(Some);
    };
    let token = valid_token(services, &token)?;
    let owner = token.as_ref().map(|token| related(token, "user"));
    let owner = owner.transpose().map_err(throwable)?.flatten();
    let (Some(token), Some(owner)) = (token, owner) else {
        tracing::warn!("the MCP server refused a token");
        return unauthorized("Invalid token").map(Some);
    };

    let user = User::from_entity(&owner).map_err(throwable)?;
    let user = user.with_default_preferences(&services.configuration);
    let (name, roles) = (user.username().to_owned(), user.get_roles());
    let may_use = services.permissions.has(&user, PERMISSION);
    let user: UserRef = Arc::new(user);
    let checked = UserChecker.check_pre_auth(&user);
    if checked
        .and_then(|()| UserChecker.check_post_auth(&user, None))
        .is_err()
    {
        tracing::warn!(user = name, "the MCP server refused an account");
        return unauthorized("User account is not allowed.").map(Some);
    }
    if !may_use.map_err(throwable)? {
        tracing::warn!(user = name, "the user has no permission for the MCP server");
        let text = "User is missing mcp_access permission.";
        return answer("forbidden", text, 403, &[("Pragma", "no-cache")]).map(Some);
    }

    let id = id(&token).map_err(throwable)?;
    tracing::info!(user = name, token = id, "a request to the MCP server");
    request.with_mut(|request| {
        let attributes = request.attributes_mut();
        attributes.set(TOKEN, Value::Object(token));
        attributes.remove(STORES_SESSION);
    });
    let token = UsernamePasswordToken::new(user, "api", roles).map_err(throwable)?;
    for name in ["api-token", "mcp-oauth-token"] {
        token.set_attribute(name, true.into()).map_err(throwable)?;
    }
    let storage = &services.token_storage;
    storage
        .set_token(Some(Arc::new(token)))
        .map_err(throwable)?;
    Ok(None)
}

/// A stored access token that is still valid.
fn valid_token(services: &Services, token: &str) -> Result<Option<Object>, Throwable> {
    let token = store::access_token(&services.database, token).map_err(throwable)?;
    let Some(token) = token else {
        return Ok(None);
    };
    let is_valid = is_later(&token, "expiresAt").map_err(throwable)?;
    Ok(is_valid.then_some(token))
}

/// The client of the access token of a request.
pub(crate) fn client_of(request: &RequestHandle) -> Option<Object> {
    let token = request.with(|request| request.attributes().get(TOKEN, Value::Null));
    related(token.as_object()?, "client").ok()?
}
