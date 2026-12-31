//! `Security/Http/Authenticator/TwoFactorAuthenticator.php` of
//! scheb/2fa-bundle, with its credentials and its handlers.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use php2rs_compatibility_tools::hash::{Output, hash_hmac};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::{TokenInterface as _, TokenRef};
use symfony_security_core::exception_object::ExceptionObject;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::{
    BadgeInterface, RememberMeBadge, UserBadge,
};
use symfony_security_http::authenticator::passport::credentials::CredentialsInterface;
use symfony_security_http::parameter_bag_utils::get_request_parameter_value;
use symfony_security_http::security_request_attributes::SecurityRequestAttributes;
use symfony_security_http::util::target_path_trait::{get_target_path, remove_target_path};

use super::super::FIREWALL;
use super::token::TwoFactorToken;
use super::{CODE_PARAMETER, COMPLETE, FORM_ROUTE, TwoFactor, USE_REMEMBER_ME};
use crate::doctrine::entity::text;
use crate::error::throwable;

/// `TwoFactorAuthenticator::class`.
const CLASS: &str = "Scheb\\TwoFactorBundle\\Security\\Http\\Authenticator\\TwoFactorAuthenticator";
/// The page after the login, if the user did not ask for one.
const DEFAULT_TARGET: &[u8] = b"/";

/// `TwoFactorCodeCredentials`: the code that a user sent.
#[derive(Debug)]
pub(super) struct CodeCredentials {
    pub(super) token: Arc<TwoFactorToken>,
    pub(super) code: String,
    is_resolved: AtomicBool,
}

impl CodeCredentials {
    /// `TwoFactorCodeCredentials::class`.
    pub(super) const CLASS: &str = "Scheb\\TwoFactorBundle\\Security\\Http\\Authenticator\\Passport\\Credentials\\TwoFactorCodeCredentials";

    /// `markResolved()`: the code is correct.
    pub(super) fn mark_resolved(&self) {
        self.is_resolved.store(true, Ordering::Relaxed);
    }
}

impl BadgeInterface for CodeCredentials {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn is_resolved(&self) -> bool {
        self.is_resolved.load(Ordering::Relaxed)
    }
}

impl CredentialsInterface for CodeCredentials {}

/// `TwoFactorAuthenticator`.
pub(super) struct TwoFactorAuthenticator(pub(super) Arc<TwoFactor>);

impl TwoFactorAuthenticator {
    /// The name for the limit of the attempts. It is not the name of the user,
    /// so that wrong codes do not count as wrong passwords.
    fn throttling_identifier(&self, token: &TwoFactorToken) -> Result<String, Throwable> {
        let name = format!("\0{}", token.get_user_identifier());
        let secret = self.0.secret.as_bytes();
        let hash = hash_hmac(b"sha256", name.as_bytes(), secret, Output::Hex);
        Ok(hash.map_err(throwable)?.to_string_lossy().into_owned())
    }
}

impl AuthenticatorInterface for TwoFactorAuthenticator {
    fn class(&self) -> &str {
        CLASS
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        self.0.is_check_request(request).map(Some)
    }

    fn authenticate(&self, request: &RequestHandle) -> Result<Passport, Throwable> {
        let Some(token) = self.0.current_token()? else {
            let message = "User is not in a two-factor authentication process.";
            return Err(throwable(Error::access_denied(message)));
        };
        self.0.check_time_limit(request, &token)?;

        let code = request.with_mut(|request| {
            get_request_parameter_value(request, CODE_PARAMETER, &PhpArray::new())
        })?;
        let identifier = self.throttling_identifier(&token)?;
        let user = token.get_user();
        let badge = UserBadge::with_loader(&identifier, move |_, _| Ok(user.clone()));
        let uses_remember_me = token.has_attribute(USE_REMEMBER_ME);
        let credentials = CodeCredentials {
            token,
            code: text(&code).unwrap_or_default(),
            is_resolved: AtomicBool::new(false),
        };
        let mut passport = Passport::new(badge.map_err(throwable)?, credentials, Vec::new());
        if uses_remember_me {
            let badge = RememberMeBadge::default();
            badge.enable();
            passport.add_badge(Arc::new(badge), None);
        }
        Ok(passport)
    }

    /// The token of the login with the password.
    fn create_token(&self, passport: &mut Passport, _: &str) -> Result<TokenRef, Throwable> {
        let credentials = passport.badge::<CodeCredentials>(CodeCredentials::CLASS);
        let credentials = credentials.ok_or_else(|| {
            let message = "The passport has no code.";
            throwable(Error::php("LogicException", message))
        })?;
        let token = Arc::clone(credentials.token.authenticated());
        token
            .set_attribute(COMPLETE, Value::Bool(true))
            .map_err(throwable)?;
        Ok(token)
    }

    fn on_authentication_success(
        &self,
        request: &RequestHandle,
        _: &TokenRef,
        _: &str,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        tracing::info!("User has been two-factor authenticated successfully.");
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        session
            .remove(SecurityRequestAttributes::AUTHENTICATION_ERROR)
            .map_err(throwable)?;
        let target = get_target_path(&*session, FIREWALL).map_err(throwable)?;
        let target = target.and_then(|target| target.to_php_string());
        if target.is_some() {
            remove_target_path(&*session, FIREWALL).map_err(throwable)?;
        }
        let path = target
            .as_ref()
            .map_or(DEFAULT_TARGET, |target| target.as_bytes());
        self.0.redirect(request, path).map(Some)
    }

    fn on_authentication_failure(
        &self,
        request: &RequestHandle,
        exception: &Error,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        tracing::info!("Two-factor authentication request failed.");
        self.0.report_failure(request)?;
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        let error = ExceptionObject::value(exception.clone());
        session
            .set(SecurityRequestAttributes::AUTHENTICATION_ERROR, error)
            .map_err(throwable)?;
        self.0.redirect(request, FORM_ROUTE.as_bytes()).map(Some)
    }

    fn is_interactive(&self) -> bool {
        true
    }
}
