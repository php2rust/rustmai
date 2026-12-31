//! The listeners of scheb/2fa-bundle: what they do when a token is made, at a
//! login, and at each page before the login is complete.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::event::{ExceptionEvent, RequestEvent, ResponseEvent};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use symfony_security_core::authentication::token::remember_me_token::REMEMBER_ME_TOKEN;
use symfony_security_core::authentication::token::token_interface::is_instance_of;
use symfony_security_core::authentication::token::username_password_token::USERNAME_PASSWORD_TOKEN;
use symfony_security_core::authentication::token::{TokenInterface as _, TokenRef};
use symfony_security_core::authentication_events::AUTHENTICATION_SUCCESS;
use symfony_security_core::event::AuthenticationSuccessEvent;
use symfony_security_core::exception::{Class, Error};
use symfony_security_http::authenticator::passport::badge::{
    BadgeInterface as _, RememberMeBadge, remember_me_badge,
};
use symfony_security_http::authenticator::token::post_authentication_token::CLASS as POST_AUTHENTICATION_TOKEN;
use symfony_security_http::event::{
    AuthenticationTokenCreatedEvent, CheckPassportEvent, LoginSuccessEvent,
};
use symfony_security_http::firewall::firewall_listener_interface::FirewallListenerInterface;
use symfony_security_http::util::target_path_trait::{
    get_target_path, remove_target_path, save_target_path,
};

use super::super::FIREWALL;
use super::authenticator::CodeCredentials;
use super::token::TwoFactorToken;
use super::{COMPLETE, INITIATED_AT, TwoFactor, USE_REMEMBER_ME, access_denied, now};
use crate::error::throwable;
use crate::event_subscriber::listen;

/// `security_tokens`: the logins that can need a code. These are the form, and
/// a login link, SAML or a plugin, which all make the second token. A
/// remember-me cookie needs no code.
const SECURITY_TOKENS: [&str; 2] = [USERNAME_PASSWORD_TOKEN, POST_AUTHENTICATION_TOKEN];
/// The page that the user asked for before the time limit, in the attributes
/// of the request.
const EXPIRED_TARGET: &str = "_scheb_two_factor_expired_target_path.secured_area";
/// `InvalidTwoFactorCodeException::getMessageKey()`. The session keeps the
/// class `CustomUserMessageAuthenticationException` with this key: the page
/// reads nothing else.
const INVALID_CODE: &str = "code_invalid";

/// Adds the listeners with the priorities of the bundle.
pub(super) fn register(
    login: &Arc<TwoFactor>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let created = AuthenticationTokenCreatedEvent::CLASS;
    listen(login, dispatcher, created, 0, begin)?;
    listen(login, dispatcher, CheckPassportEvent::CLASS, 0, check_code)?;
    let success = LoginSuccessEvent::CLASS;
    listen(login, dispatcher, success, -63, suppress_remember_me)?;
    let last = i64::MAX - 1;
    listen(
        login,
        dispatcher,
        AUTHENTICATION_SUCCESS,
        last,
        suppress_success,
    )?;
    listen(
        login,
        dispatcher,
        KernelEvents::REQUEST,
        1,
        check_time_limit,
    )?;
    listen(login, dispatcher, KernelEvents::RESPONSE, 1, finish_page)?;
    listen(
        login,
        dispatcher,
        KernelEvents::EXCEPTION,
        2,
        handle_exception,
    )
}

impl TwoFactor {
    /// `TwoFactorCondition`: a user who has a remember-me cookie gave the code
    /// before.
    fn needs_code(&self, request: &RequestHandle, name: &str) -> Result<bool, Throwable> {
        // Clients of the API send a token, not a password.
        let (uri, route) = request.with_mut(|request| {
            let route = request.attributes().get("_route", Value::Null);
            request
                .get_request_uri()
                .map(|uri| (uri, route))
                .map_err(throwable)
        })?;
        if uri.as_bytes().starts_with(b"/api/") {
            return Ok(false);
        }
        if route == Value::from("link_login_check") {
            return Ok(true);
        }
        let current = self.token_storage.get_token().map_err(throwable)?;
        Ok(current.is_none_or(|token| {
            !is_instance_of(&*token, REMEMBER_ME_TOKEN) || token.get_user_identifier() != name
        }))
    }
}

/// `AuthenticationTokenListener`: the login needs a code too.
fn begin(login: &TwoFactor, event: &mut AuthenticationTokenCreatedEvent) -> Result<(), Throwable> {
    let token = Arc::clone(event.get_authenticated_token());
    if !SECURITY_TOKENS.contains(&token.class()) || token.has_attribute(COMPLETE) {
        return Ok(());
    }
    let (Some(user), Some(request)) = (token.get_user(), login.request_stack.get_main_request())
    else {
        return Ok(());
    };
    if !login.needs_code(&request, &user.get_user_identifier())? {
        return Ok(());
    }
    let mut active = Vec::new();
    for provider in &login.providers {
        if provider.is_active(&user).map_err(throwable)? {
            active.push(provider.name());
        }
    }
    if active.is_empty() {
        return Ok(());
    }
    let token = TwoFactorToken::new(token, FIREWALL, active);
    token
        .set_attribute(INITIATED_AT, Value::Int(now()))
        .map_err(throwable)?;
    event.set_authenticated_token(Arc::new(token));
    Ok(())
}

/// `CheckTwoFactorCodeListener`.
fn check_code(login: &TwoFactor, event: &mut CheckPassportEvent) -> Result<(), Throwable> {
    let passport = event.get_passport();
    let Some(credentials) = passport.badge::<CodeCredentials>(CodeCredentials::CLASS) else {
        return Ok(());
    };
    if credentials.is_resolved() {
        return Ok(());
    }
    let fail = |message: String| Err(throwable(Error::new(Class::Authentication, message)));
    let token = &credentials.token;
    let Some(name) = token.current_provider() else {
        return fail("There is no active two-factor provider.".to_owned());
    };
    if !token.is_prepared(&name) {
        return fail(format!(
            "The two-factor provider \"{name}\" has not been prepared."
        ));
    }
    let (Some(provider), Some(user)) = (login.provider(&name), token.get_user()) else {
        return fail(format!("Two-factor provider \"{name}\" not found."));
    };
    if !provider
        .is_valid_code(&user, &credentials.code)
        .map_err(throwable)?
    {
        let error = Error::custom_user_message(INVALID_CODE, PhpArray::default());
        return Err(throwable(error));
    }
    credentials.mark_resolved();
    Ok(())
}

/// `SuppressRememberMeListener`: the user gets the cookie after the code.
fn suppress_remember_me(_: &TwoFactor, event: &mut LoginSuccessEvent) -> Result<(), Throwable> {
    let token = TwoFactorToken::of(Arc::clone(event.get_authenticated_token()));
    let passport = event.get_passport();
    let badge = passport.badge::<RememberMeBadge>(remember_me_badge::CLASS);
    if let (Some(badge), Some(token)) = (badge.filter(|badge| badge.is_enabled()), token) {
        badge.disable();
        token
            .set_attribute(USE_REMEMBER_ME, Value::Bool(true))
            .map_err(throwable)?;
    }
    Ok(())
}

/// `AuthenticationSuccessEventSuppressor`: the login is not complete.
#[expect(clippy::unnecessary_wraps, reason = "`listen` takes such a function")]
fn suppress_success(
    _: &TwoFactor,
    event: &mut AuthenticationSuccessEvent,
) -> Result<(), Throwable> {
    if TwoFactorToken::of(Arc::clone(event.get_authentication_token())).is_some() {
        event.stop_propagation();
    }
    Ok(())
}

/// `TwoFactorExpirationListener::onKernelRequest()`: the form is not the page
/// to show after a new login.
fn check_time_limit(login: &TwoFactor, event: &mut RequestEvent) -> Result<(), Throwable> {
    let request = event.get_request();
    if !event.is_main_request()
        || !request.with(|request| request.has_session(false))
        || !login.is_form_request(request)?
    {
        return Ok(());
    }
    let Some(token) = login.current_token()? else {
        return Ok(());
    };
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let target = get_target_path(&*session, FIREWALL).map_err(throwable)?;
    login.check_time_limit(request, &token).inspect_err(|_| {
        let target = target.unwrap_or_else(|| Value::from(""));
        request.with_mut(|request| request.attributes_mut().set(EXPIRED_TARGET, target));
    })
}

/// `TwoFactorProviderPreparationListener` and
/// `TwoFactorExpirationListener::onKernelResponse()`.
fn finish_page(login: &TwoFactor, event: &mut ResponseEvent) -> Result<(), Throwable> {
    let request = event.get_request();
    if !event.is_main_request() || !request.with(|request| request.has_session(false)) {
        return Ok(());
    }
    if login.is_form_request(request)?
        && let Some(token) = login.current_token()?
        && let Some(provider) = token.current_provider()
    {
        // The user saw the form, so a code can come now.
        token.set_prepared(&provider);
    }

    let target = request.with_mut(|request| {
        let target = request.attributes().get(EXPIRED_TARGET, Value::Null);
        request.attributes_mut().remove(EXPIRED_TARGET);
        target
    });
    if let Value::String(target) = target {
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        if target.as_bytes().is_empty() {
            remove_target_path(&*session, FIREWALL)
        } else {
            save_target_path(&*session, FIREWALL, PhpString::clone(&target))
        }
        .map_err(throwable)?;
    }
    Ok(())
}

/// Whether an `AccessDeniedException` is the error or a reason of it.
fn is_access_denied(error: &Throwable) -> bool {
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(&**error);
    while let Some(error) = current {
        if let Some(error) = error.downcast_ref::<Error>()
            && matches!(error.class, Class::AccessDenied(_))
        {
            return true;
        }
        current = error.source();
    }
    false
}

/// `ExceptionListener`: a closed page shows the form for the code.
fn handle_exception(login: &TwoFactor, event: &mut ExceptionEvent) -> Result<(), Throwable> {
    if is_access_denied(event.get_throwable()) && login.current_token()?.is_some() {
        let response = login.ask_for_code(event.get_request())?;
        event.allow_custom_response_code();
        event.set_response(response);
    }
    Ok(())
}

/// `TwoFactorAccessListener`.
pub(super) struct TwoFactorAccessListener(pub(super) Arc<TwoFactor>);

impl FirewallListenerInterface for TwoFactorAccessListener {
    fn class(&self) -> &'static str {
        "Scheb\\TwoFactorBundle\\Security\\Http\\Firewall\\TwoFactorAccessListener"
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        self.0
            .is_public_page(request)
            .map(|is_public| Some(!is_public))
    }

    fn authenticate(&self, event: &mut RequestEvent) -> Result<(), Throwable> {
        let request = event.get_request();
        if self.0.is_check_request(request)? || self.0.is_form_request(request)? {
            return Ok(());
        }
        let Some(token) = self.0.current_token()? else {
            return Ok(());
        };
        self.0.check_time_limit(request, &token)?;
        let token: TokenRef = token;
        if self.0.is_accessible(request, &token)? {
            return Ok(());
        }
        let message = "User is in a two-factor authentication process.";
        Err(access_denied(message, request))
    }

    fn get_priority(&self) -> i64 {
        -191
    }
}
