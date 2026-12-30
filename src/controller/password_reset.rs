//! `src/Controller/Security/PasswordResetController.php`: a mail with a login
//! link for a user who forgot the password.

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_rate_limiter::rate_limiter_factory::RateLimiterFactory;
use symfony_rate_limiter::rate_limiter_factory_interface::RateLimiterFactoryInterface as _;
use symfony_rate_limiter::storage::in_memory_storage::InMemoryStorage;
use symfony_security_core::user::user_interface::UserRef;
use symfony_security_csrf::csrf_token::CsrfToken;
use symfony_security_http::login_link::login_link_handler::LoginLinkHandlerInterface as _;

use super::{Body, action, redirect_to_route, render};
use crate::error::throwable;
use crate::repository::user::find_by_identifier;
use crate::security::login_link;
use crate::services::Services;
use crate::user::User;
use crate::user::entity::{
    has_requested_password, is_internal, mark_password_requested, mark_password_reset_link,
};

const CLASS: &str = "App\\Controller\\Security\\PasswordResetController";
/// `CSRF_TOKEN`.
const CSRF_TOKEN: &str = "password_reset";
/// The page that tells the user to read the mail.
const CHECK_EMAIL: &str = "resetting_check_email";
/// The requests that an address can send in an hour.
const MAX_REQUESTS: i64 = 10;

/// The requests of this process. All requests count in the same storage.
static REQUESTS: LazyLock<Arc<InMemoryStorage>> = LazyLock::new(Arc::default);

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, body: Body| action(services, CLASS, name, Vec::new(), body);
    Class::new(CLASS)
        .with_method(action("requestAction", request_reset))
        .with_method(action("sendEmailAction", send_email))
        .with_method(action("checkEmailAction", check_email))
}

/// `checkIsEnabled()`. The link has the host of the request, so the server
/// must know its own names.
fn check_is_enabled(services: &Services) -> Result<(), Throwable> {
    if !services.configuration.is_password_reset_active() {
        let arguments = HttpArgs::message("Not Found");
        return Err(HttpException::not_found(arguments).throwable());
    }
    if !services.notifications.has_trusted_host() {
        let arguments = HttpArgs::message(
            "Password reset is deactivated, because \"TRUSTED_HOSTS\" is not configured. \
             Set the environment variable or deactivate \"Password reset\" in the system \
             configuration.",
        );
        return Err(HttpException::new(503, arguments).throwable());
    }
    Ok(())
}

/// `requestAction()`: the form for the name or the address.
fn request_reset(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_enabled(services)?;
    if services.is_granted("IS_AUTHENTICATED")? {
        return redirect_to_route(services, request, "homepage");
    }
    let template = "security/password-reset/request.html.twig";
    render(services, request, template, php_array![])
}

/// `$resetPasswordLimiter->create($request->getClientIp())->consume()`.
fn is_accepted(request: &RequestHandle) -> Result<bool, Throwable> {
    let config = php_array![
        "id" => "reset_password",
        "policy" => "fixed_window",
        "limit" => MAX_REQUESTS,
        "interval" => "1 hour",
    ];
    let factory =
        RateLimiterFactory::new(&config, Arc::clone(&*REQUESTS) as _).map_err(throwable)?;
    let address = request
        .with_mut(Request::get_client_ip)
        .map_err(throwable)?;
    let address = address.map(|address| address.to_string_lossy().into_owned());
    let limiter = factory.create(address.as_deref()).map_err(throwable)?;
    let limit = limiter.consume(1).map_err(throwable)?;
    Ok(limit.is_accepted())
}

/// Sends the mail, if there is such a user.
fn send_link(
    services: &Services,
    request: &RequestHandle,
    username: &str,
    has_token: bool,
) -> Result<(), Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let user = if has_token && !username.is_empty() {
        match find_by_identifier(manager, username).map_err(throwable)? {
            Some(user) => Some(user),
            None => return Ok(()),
        }
    } else {
        None
    };
    let tokens = &services.csrf_tokens;
    tokens.refresh_token(CSRF_TOKEN).map_err(throwable)?;
    let Some(user) = user else {
        return Ok(());
    };
    let configuration = &services.configuration;
    let retry = configuration.password_reset_retry_lifetime();
    if !is_internal(&user).map_err(throwable)?
        || has_requested_password(&user, retry).map_err(throwable)?
    {
        return Ok(());
    }
    let owner: UserRef = Arc::new(User::from_entity(&user).map_err(throwable)?);
    let lifetime = configuration.password_reset_token_lifetime();
    let link = login_link::handler(services)?
        .create_login_link(&owner, Some(request), Some(lifetime), &php_array![])
        .map_err(throwable)?;
    let link = link.get_url();
    mark_password_reset_link(&user, link).map_err(throwable)?;
    let mails = &services.notifications;
    mails.send_password_reset(&user, link).map_err(throwable)?;
    // Only after the mail, or else the user could not ask for a new one.
    mark_password_requested(&user).map_err(throwable)?;
    let service = services.user_service(request, &User::guest(&super::locale(request)))?;
    service
        .save(&user)
        .map_err(|error| throwable(error.into_thrown()))
}

/// `sendEmailAction()`. The answer is always the same, so that nobody finds
/// out who has an account.
fn send_email(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_enabled(services)?;
    if services.is_granted("IS_AUTHENTICATED")? {
        return redirect_to_route(services, request, "homepage");
    }
    if !is_accepted(request)? {
        let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
        return Response::new(None::<&str>, 429, headers).map_err(throwable);
    }
    let field = |name: &str| {
        let value = request.with(|request| request.request().get(name, Value::Null));
        value.map_err(throwable).map(|value| match value {
            Value::String(text) => Some(text.to_string_lossy().into_owned()),
            _ => None,
        })
    };
    let (username, token) = (field("username")?, field("_csrf_token")?);
    let tokens = &services.csrf_tokens;
    let has_token = token.is_some_and(|token| {
        let token = CsrfToken::new(CSRF_TOKEN, Some(&token));
        tokens.is_token_valid(&token).unwrap_or(false)
    });
    let username = username.unwrap_or_default();
    // The page does not tell the guest about an error, and Kimai does not
    // even have it in the log.
    if let Err(error) = send_link(services, request, &username, has_token) {
        tracing::warn!(%error, "no mail for a new password");
    }
    redirect_to_route(services, request, CHECK_EMAIL)
}

/// `checkEmailAction()`.
fn check_email(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_enabled(services)?;
    let lifetime = services.configuration.password_reset_retry_lifetime();
    let template = "security/password-reset/check_email.html.twig";
    let parameters = php_array!["tokenLifetime" => lifetime];
    render(services, request, template, parameters)
}
