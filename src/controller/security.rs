//! `src/Controller/Security/SecurityController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::authentication::authentication_utils::AuthenticationUtils;

use super::{action, redirect_to_route, render};
use crate::error::throwable;
use crate::services::Services;
use crate::twig::object::view_object;

const CLASS: &str = "App\\Controller\\Security\\SecurityController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "loginAction", Vec::new(), login))
}

/// `loginAction()`. The page `security/unlock.html.twig` for remembered users
/// is not ported: they get the login page.
fn login(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if services.is_granted("IS_AUTHENTICATED_FULLY")? {
        return redirect_to_route(services, request, "homepage");
    }

    let utils = AuthenticationUtils::new(services.request_stack.clone());
    let error = utils
        .get_last_authentication_error(true)
        .map_err(throwable)?;
    let last_username = utils.get_last_username().map_err(throwable)?;
    let token = services
        .csrf_tokens
        .get_token("authenticate")
        .map_err(throwable)?;
    let is_saml_active = services.configuration.is_saml_active();
    let saml = view_object(
        "App\\Configuration\\SamlConfiguration",
        [("isActivated", Value::Bool(is_saml_active))],
    );
    let parameters = php_array![
        "last_username" => last_username,
        "error" => error.unwrap_or(Value::Null),
        "csrf_token" => token.get_value(),
        "saml_config" => saml,
    ];
    render(services, request, "security/login.html.twig", parameters)
}
