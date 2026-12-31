//! `Security/OidcAuthenticator.php`.

use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::Value;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::user_badge::UserBadge;
use symfony_security_http::authenticator::token::PostAuthenticationToken;

use crate::account::resolve;
use crate::client::{Stop, complete};
use crate::controller::{FAILED, path, redirect};
use crate::settings::{Settings, is_enabled};

const CALLBACK: &str = "kimai_oidc_callback";
const HOMEPAGE: &str = "homepage";

/// `OidcAuthenticator`.
pub(crate) struct OidcAuthenticator(pub(crate) Arc<Services>);

impl OidcAuthenticator {
    /// The user who comes back from the provider.
    fn user(&self, request: &RequestHandle) -> Result<User, Stop> {
        let services = &self.0;
        let settings = Settings::read()?;
        let claims = complete(&settings, request)?;
        let user = resolve(&settings, &services.database, &claims);
        let user = user.map_err(throwable)??;
        let user = User::from_entity(&user).map_err(throwable)?;
        Ok(user.with_default_preferences(&services.configuration))
    }

    fn answer(&self, route: &str) -> Result<Option<ResponseHandle>, Throwable> {
        let address = path(&self.0, route)?;
        Ok(Some(ResponseHandle::new(redirect(address)?)))
    }
}

impl AuthenticatorInterface for OidcAuthenticator {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\OidcBundle\\Security\\OidcAuthenticator"
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        let is_supported = request.with_mut(|request| -> Result<bool, Throwable> {
            let route = request.attributes().get("_route", Value::Null);
            let is_callback = route.to_php_string().is_some_and(|route| route == CALLBACK);
            Ok(is_callback && request.is_method("GET").map_err(throwable)?)
        });
        Ok(Some(is_enabled() && is_supported?))
    }

    fn is_interactive(&self) -> bool {
        true
    }

    fn authenticate(&self, request: &RequestHandle) -> Result<Passport, Throwable> {
        let user = match self.user(request) {
            Ok(user) => user,
            Err(Stop::Error(error)) => return Err(error),
            Err(Stop::Failure(reason)) => {
                tracing::warn!("Kimai OIDC callback failed. {reason}");
                let error = Error::new(Class::Authentication, "OpenID Connect sign-in failed.");
                return Err(throwable(error));
            }
        };
        let name = user.username().to_owned();
        let user: UserRef = Arc::new(user);
        let load = move |_: &str, _: Option<&_>| Ok(Some(Arc::clone(&user)));
        let badge = UserBadge::with_loader(&name, load).map_err(throwable)?;
        Ok(Passport::self_validating(badge, Vec::new()))
    }

    fn create_token(&self, passport: &mut Passport, firewall: &str) -> Result<TokenRef, Throwable> {
        let user = passport.get_user().map_err(throwable)?;
        let roles = user.get_roles();
        let token = PostAuthenticationToken::new(user, firewall, roles).map_err(throwable)?;
        Ok(token.into_ref())
    }

    fn on_authentication_success(
        &self,
        _: &RequestHandle,
        _: &TokenRef,
        _: &str,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        self.answer(HOMEPAGE)
    }

    fn on_authentication_failure(
        &self,
        _: &RequestHandle,
        error: &Error,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        tracing::debug!("the sign-in failed: {error:?}");
        self.answer(FAILED)
    }
}
