//! `src/Controller/ProfileController.php`, `createAccessToken()` and
//! `apiTokenAction()`, and `deleteApiToken()` of
//! `src/API/UserController.php`: the tokens of a user for the API.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;
use symfony_security_core::exception::Error as SecurityError;

use super::entity_pages::signed_in;
use super::form_page::{UPDATE_SUCCESS, empty_response, is_sent};
use super::profile::Profile;
use super::timesheet_form::find;
use super::{deny_access_unless_granted, flash, redirect_to, render, url};
use crate::access_token::{self, connect_payload};
use crate::doctrine::entity::{id, read, text};
use crate::doctrine::mapping::ACCESS_TOKEN;
use crate::error::throwable;
use crate::form::access_token::ACCESS_TOKEN_FORM;
use crate::services::Services;

/// The permission for the pages.
const ATTRIBUTE: &str = "api-token";
/// The new token in the session: the database does not have it, and the page
/// shows it one time.
const NEW_TOKEN: &str = "_show_access_token";
/// The parameter of the page that does not show the new token.
const HIDES: &str = "hide-token";

/// `createAccessToken($profile)`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, ATTRIBUTE)?;
    let token = access_token::new(&profile.user).map_err(throwable)?;
    let action = profile.url("user_profile_access_token", None)?;
    let options = php_array!["action" => action, "method" => "POST"];
    let form = services
        .form_factory(request, &profile.viewer)?
        .create(ACCESS_TOKEN_FORM, Value::Object(token.clone()), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        services.database.store(&token).map_err(throwable)?;
        flash(request, "success", UPDATE_SUCCESS)?;
        let field = |name| read(&token, name).map_err(throwable);
        let created = php_array!["id" => field("id")?, "token" => field("plainToken")?];
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        session.set(NEW_TOKEN, created.into()).map_err(throwable)?;
        let name = read(&profile.user, "username").map_err(throwable)?;
        let parameters = php_array!["username" => name, HIDES => "1"];
        let address = url(services, "user_profile_api_token", parameters)?;
        return redirect_to(address.to_php_string().unwrap_or_default(), 302);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "access_token" => Value::Object(token),
        "user" => profile.value(),
        "form" => view_object(&view),
    ];
    render(services, request, "user/access-token.html.twig", parameters)
}

/// The token that the user made just before, with its text. The session
/// forgets it.
fn created_token(
    request: &RequestHandle,
    tokens: &[Object],
) -> Result<Option<(Object, String)>, Throwable> {
    let is_hidden = request.with(|request| request.query().has(HIDES));
    if is_hidden {
        return Ok(None);
    }
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let created = session.remove(NEW_TOKEN).map_err(throwable)?;
    let Value::Array(created) = created else {
        return Ok(None);
    };
    let Some(plain) = created.get(&Key::from("token")).and_then(text) else {
        return Ok(None);
    };
    let known = created.get(&Key::from("id")).map_or(0, to_int);
    for token in tokens {
        if id(token).map_err(throwable)? == known {
            return Ok(Some((token.clone(), plain)));
        }
    }
    Ok(None)
}

/// `apiTokenAction($profile)`.
pub(super) fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, ATTRIBUTE)?;
    let manager = services.database.manager().map_err(throwable)?;
    let tokens = access_token::find_for_user(manager, &profile.user).map_err(throwable)?;
    let created = created_token(request, &tokens)?;
    let home = services
        .router
        .generate(b"home", PhpArray::new(), ReferenceType::AbsoluteUrl)
        .map_err(throwable)?;
    let home = home.to_string_lossy();
    let home = home.trim_end_matches('/');
    let payload = created
        .as_ref()
        .map(|(_, plain)| connect_payload(home, plain));
    let (token, plain) = created.unzip();
    let or_null = |text: Option<String>| text.map_or(Value::Null, Value::from);
    let mut parameters = profile.parameters_with_help(ATTRIBUTE, "user-api.html");
    for (name, value) in [
        ("created_token", token.map_or(Value::Null, Value::Object)),
        ("created_plain_token", or_null(plain)),
        (
            "access_tokens",
            PhpArray::list(tokens.into_iter().map(Value::Object)).into(),
        ),
        ("api_url", format!("{home}/api").into()),
        ("qr_code_payload", or_null(payload)),
    ] {
        parameters.insert(name, value);
    }
    render(services, request, "user/api-token.html.twig", parameters)
}

/// `deleteApiToken($accessToken)` of the API.
pub(super) fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let token = find(services, ACCESS_TOKEN, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let owner = read(&token, "user").map_err(throwable)?;
    let user = Value::new_object(signed_in(services)?);
    for (subject, message) in [
        (user, "User has no access to API tokens"),
        (owner, "You are not allowed to delete this access token"),
    ] {
        if !services.is_granted_on(ATTRIBUTE, &subject)? {
            return Err(throwable(SecurityError::access_denied(message)));
        }
    }
    services.database.remove(&token).map_err(throwable)?;
    empty_response()
}
