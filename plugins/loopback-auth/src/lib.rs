//! A port of [`LoopbackAuthBundle`](https://github.com/moonexpr/kimai-loopback-auth-plugin).
//!
//! Signs a user in without a password when a trusted server in front of this program
//! says who it is.
//!
//! In Kimai, the web server gives the name to PHP with the `FastCGI` parameter
//! `REMOTE_USER`. This program has no `FastCGI`, so the server sends the name in a
//! header. `LOOPBACK_AUTH_USER_HEADER` has the name of that header; without it, the
//! plugin does nothing. The server must replace this header in each request, or
//! else each client can be each user. `LOOPBACK_AUTH_TRUSTED_IPS` has the addresses
//! of the trusted servers; without it, only this computer is trusted.

use std::env;
use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_http_foundation::ip_utils::check_ip;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::user_badge::UserBadge;
use symfony_security_http::authenticator::token::PostAuthenticationToken;

const HEADER: &str = "LOOPBACK_AUTH_USER_HEADER";
const TRUSTED: &str = "LOOPBACK_AUTH_TRUSTED_IPS";
/// The addresses of this computer.
const LOOPBACK: [&str; 2] = ["127.0.0.1", "::1"];

/// `LoopbackAuthenticator`.
struct LoopbackAuthenticator {
    services: Arc<Services>,
    provider: Arc<dyn UserProviderInterface>,
    header: String,
    /// `$trustedIps`.
    trusted: Vec<String>,
}

impl LoopbackAuthenticator {
    /// `REMOTE_USER`.
    fn name(&self, request: &RequestHandle) -> Option<String> {
        let name = request.with(|request| request.headers().get(&self.header, None))?;
        let name = name.to_string_lossy().into_owned();
        (!name.is_empty()).then_some(name)
    }

    /// The other end of the connection is a trusted server. This is not the
    /// address that a proxy sends in a header.
    fn is_trusted(&self, request: &RequestHandle) -> Result<bool, Throwable> {
        let address = request.with(|request| request.server().get("REMOTE_ADDR", Value::Null));
        let Some(address) = address.to_php_string() else {
            return Ok(false);
        };
        let trusted: Vec<_> = self.trusted.iter().map(String::as_str).collect();
        check_ip(&address.to_string_lossy(), &trusted).map_err(throwable)
    }
}

impl AuthenticatorInterface for LoopbackAuthenticator {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\LoopbackAuthBundle\\Security\\LoopbackAuthenticator"
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        let Some(name) = self.name(request) else {
            return Ok(Some(false));
        };
        if !self.is_trusted(request)? {
            return Ok(Some(false));
        }
        let token = self.services.token_storage.get_token().map_err(throwable)?;
        Ok(Some(
            token.is_none_or(|token| token.get_user_identifier() != name),
        ))
    }

    fn authenticate(&self, request: &RequestHandle) -> Result<Passport, Throwable> {
        let name = self.name(request).unwrap_or_default();
        let provider = Arc::clone(&self.provider);
        let load =
            move |name: &str, _: Option<&_>| provider.load_user_by_identifier(name).map(Some);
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
        Ok(None)
    }

    /// The user gets the page for the sign-in.
    fn on_authentication_failure(
        &self,
        _: &RequestHandle,
        _: &Error,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        Ok(None)
    }
}

/// The addresses in a text with commas.
fn trusted(text: &str) -> Vec<String> {
    let addresses = text.split(',').map(str::trim);
    let addresses: Vec<_> = addresses.filter(|address| !address.is_empty()).collect();
    let addresses = if addresses.is_empty() {
        &LOOPBACK[..]
    } else {
        &addresses
    };
    addresses.iter().copied().map(str::to_owned).collect()
}

/// The plugin.
pub struct LoopbackAuth;

impl Plugin for LoopbackAuth {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "LoopbackAuthBundle",
            name: "LoopbackAuth",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn authenticators(
        &self,
        services: &Arc<Services>,
        internal: &Arc<dyn UserProviderInterface>,
    ) -> Result<Vec<Arc<dyn AuthenticatorInterface>>, Throwable> {
        let header = env::var(HEADER).unwrap_or_default();
        if header.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![Arc::new(LoopbackAuthenticator {
            services: Arc::clone(services),
            provider: Arc::clone(internal),
            header,
            trusted: trusted(&env::var(TRUSTED).unwrap_or_default()),
        })])
    }
}
