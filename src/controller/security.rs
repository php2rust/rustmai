//! `src/Controller/Security/SecurityController.php`, and the page for the
//! code of a two-factor login.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_http::authentication::authentication_utils::AuthenticationUtils;

use super::{action, redirect_to_route, render};
use crate::error::throwable;
use crate::security::two_factor::TwoFactor;
use crate::services::Services;
use crate::twig::object::view_object;

const CLASS: &str = "App\\Controller\\Security\\SecurityController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "loginAction", Vec::new(), login))
}

/// The controller of the form for the code.
pub(super) fn two_factor_class(services: &Arc<Services>) -> Class {
    let class = "scheb_two_factor.form_controller";
    Class::new(class).with_method(action(services, class, "form", Vec::new(), two_factor))
}

/// `FormController::form()` of scheb/2fa-bundle.
fn two_factor(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let token = services.token_storage.get_token().map_err(throwable)?;
    let logout_path = || services.renderer.logout_urls.get_logout_path(None);
    let variables = TwoFactor::form_variables(token, request, logout_path)?;
    render(services, request, "security/2fa.html.twig", variables)
}

/// `loginAction()`. A remembered user only has to type the password.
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
        [
            ("isActivated", Value::Bool(is_saml_active)),
            ("getTitle", services.configuration.find("saml.title")),
            ("getProvider", services.configuration.find("saml.provider")),
        ],
    );
    let parameters = php_array![
        "last_username" => last_username,
        "error" => error.unwrap_or(Value::Null),
        "csrf_token" => token.get_value(),
        "saml_config" => saml,
    ];
    let can_unlock = services.is_granted("IS_AUTHENTICATED_REMEMBERED")?
        && services.configuration.is_login_form_active()
        && (services.current_user()?).is_some_and(|user| user.has_password_login());
    let template = if can_unlock {
        "security/unlock.html.twig"
    } else {
        "security/login.html.twig"
    };
    render(services, request, template, parameters)
}
