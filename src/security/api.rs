//! `src/API/Authentication/*.php`: the firewall `api`, for clients with an
//! access token, and `src/Voter/ApiVoter.php`.
//!
//! Not ported: the count of the requests with the old API password
//! (`TokenAuthenticator`), which are refused also without it.

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::url::rawurldecode;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_event_dispatcher::{EventDispatcher, EventDispatcherInterface, Listener, Object};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_matcher_interface::RequestMatcherInterface;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::authentication::AuthenticationTrustResolver;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::authorization::voter::voter::{self, Voter};
use symfony_security_core::authorization::voter::voter_interface::{Vote, VoterInterface};
use symfony_security_core::exception::Class;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::access_token::{
    AccessTokenHandlerInterface, HeaderAccessTokenExtractor,
};
use symfony_security_http::authentication::AuthenticationSuccessHandlerInterface;
use symfony_security_http::authentication::authenticator_manager::{
    AuthenticatorInterface, AuthenticatorManager, AuthenticatorObject,
};
use symfony_security_http::authentication::expose_security_level::ExposeSecurityLevel;
use symfony_security_http::authenticator::access_token_authenticator::AccessTokenAuthenticator;
use symfony_security_http::authenticator::passport::badge::UserBadge;
use symfony_security_http::event::CheckPassportEvent;
use symfony_security_http::event_listener::user_checker_listener::UserCheckerListener;
use symfony_security_http::event_listener::user_provider_listener::UserProviderListener;
use symfony_security_http::firewall::access_listener::AccessListener;
use symfony_security_http::firewall::authenticator_manager_listener::AuthenticatorManagerListener;
use symfony_security_http::firewall::exception_listener::{
    ExceptionListener, ExceptionListenerOptions,
};
use symfony_security_http::firewall_map::FirewallListeners;

use super::access_map;
use super::permissions::RolePermissionManager;
use super::provider::UserChecker;
use crate::access_token::hash_of;
use crate::doctrine::RequestDatabase;
use crate::error::throwable;
use crate::event_subscriber::login::register_login;
use crate::event_subscriber::register_plugins;
use crate::services::Services;
use crate::user::User;

/// The name of the firewall.
const FIREWALL: &str = "api";
/// The attribute of a token that came from an access token.
pub const TOKEN_ATTRIBUTE: &str = "api-token";
/// The seconds before a new request changes `last_usage` again.
const USAGE_INTERVAL: i64 = 60;

/// `ApiRequestMatcher::matches($request)`: a request of a browser with a
/// session goes to the other firewall.
///
/// # Errors
///
/// The address of the request is not valid.
pub fn uses_api_firewall(request: &mut Request) -> Result<bool, Throwable> {
    let url = request.get_request_uri().map_err(throwable)?;
    let url = rawurldecode(url.as_bytes());
    if !url.starts_with(b"/api/") || url.starts_with(b"/api/doc") {
        return Ok(false);
    }
    let headers = request.headers();
    let has_token = headers
        .get("Authorization", None)
        .is_some_and(|value| value.as_bytes().starts_with(b"Bearer "));
    if has_token || (headers.has("X-AUTH-USER") && headers.has("X-AUTH-TOKEN")) {
        return Ok(true);
    }
    Ok(!request.has_previous_session().map_err(throwable)?)
}

/// `ApiRequestMatcher`.
#[derive(Debug)]
pub(super) struct ApiRequestMatcher;

impl RequestMatcherInterface for ApiRequestMatcher {
    fn matches(&self, request: &mut Request) -> Result<bool, Throwable> {
        uses_api_firewall(request)
    }
}

/// `AccessTokenHandler`: finds the user of a token.
struct AccessTokenHandler {
    database: Arc<RequestDatabase>,
}

/// A time of the database, which is in UTC.
fn time(row: &PhpArray, name: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(Value::String(text)) = row.get(&Key::from(name)) else {
        return Ok(None);
    };
    let zone = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    let date = DateTimeImmutable::new(&text.to_string_lossy(), Some(&zone));
    date.map(Some).map_err(|error| thrown(&error))
}

impl AccessTokenHandler {
    /// The name of the user of a token, or why the token is refused.
    fn find(&self, token: &str) -> Result<Result<String, &'static str>, Thrown> {
        let token = hash_of(token)?;
        let rows = self.database.rows(
            "SELECT t.id, t.last_usage, t.expires_at, u.username FROM kimai2_access_token t \
             INNER JOIN kimai2_users u ON u.id = t.user_id WHERE t.token = ?",
            &php_array![Value::String(token)],
        )?;
        let Some(row) = rows.first() else {
            return Ok(Err("Invalid credentials."));
        };
        let now = DateTimeImmutable::now();
        if time(row, "expires_at")?.is_some_and(|date| date <= now) {
            return Ok(Err("Invalid token."));
        }
        let last_usage = time(row, "last_usage")?;
        let is_recent = last_usage
            .is_some_and(|date| now.get_timestamp() <= date.get_timestamp() + USAGE_INTERVAL);
        let field = |name| row.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
        if !is_recent {
            let zone = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
            let now = now.set_timezone(&zone).format("Y-m-d H:i:s");
            let sql = "UPDATE kimai2_access_token SET last_usage = ? WHERE id = ?";
            self.database.execute(sql, &php_array![now, field("id")])?;
        }
        let name = field("username").to_php_string().unwrap_or_default();
        Ok(Ok(name.to_string_lossy().into_owned()))
    }
}

impl AccessTokenHandlerInterface for AccessTokenHandler {
    fn get_user_badge_from(&self, access_token: &str) -> Result<UserBadge, Error> {
        match self.find(access_token).map_err(Error::thrown)? {
            Ok(name) => UserBadge::new(&name, None, None, None),
            Err(message) => Err(Error::new(Class::BadCredentials, message)),
        }
    }
}

/// `AccessTokenSuccessHandler`: marks the token for the voter.
struct AccessTokenSuccessHandler;

impl AuthenticationSuccessHandlerInterface for AccessTokenSuccessHandler {
    fn on_authentication_success(
        &self,
        _: &RequestHandle,
        token: &TokenRef,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        token
            .set_attribute(TOKEN_ATTRIBUTE, Value::Bool(true))
            .map_err(throwable)?;
        Ok(None)
    }
}

/// `ApiRequestMatcher` and the listeners for the access tokens.
pub(super) fn firewall(
    services: &Arc<Services>,
    provider: &Arc<dyn UserProviderInterface>,
) -> Result<FirewallListeners, Throwable> {
    let authenticator: Arc<dyn AuthenticatorInterface> = Arc::new(AccessTokenAuthenticator::new(
        Arc::new(AccessTokenHandler {
            database: Arc::clone(&services.database),
        }),
        Arc::new(HeaderAccessTokenExtractor::default()),
        Some(Arc::clone(provider)),
        Some(Arc::new(AccessTokenSuccessHandler)),
        None,
        None,
    ));
    listeners(services, provider, &authenticator)
}

/// The listeners of a firewall without a session. It has a dispatcher of its own, because the
/// limit of the failed logins, the session and the remember-me cookie are only
/// for the other firewall.
pub(super) fn listeners(
    services: &Arc<Services>,
    provider: &Arc<dyn UserProviderInterface>,
    authenticator: &Arc<dyn AuthenticatorInterface>,
) -> Result<FirewallListeners, Throwable> {
    let dispatcher = EventDispatcher::new();
    let provider_listener: Object = Arc::new(UserProviderListener::new(Arc::clone(provider)));
    let listener = Listener::method(&provider_listener, "checkPassport");
    dispatcher
        .add_listener(CheckPassportEvent::CLASS, listener, 2048)
        .map_err(throwable)?;
    let checker = UserCheckerListener::new(Arc::new(UserChecker), None, false);
    dispatcher
        .add_subscriber(Arc::new(checker))
        .map_err(throwable)?;
    register_login(services, &dispatcher)?;
    register_plugins(services, &dispatcher)?;

    let token_storage = &services.token_storage;
    let manager = AuthenticatorManager::new(
        vec![AuthenticatorObject::value(authenticator)],
        Arc::clone(token_storage) as _,
        Arc::new(dispatcher),
        FIREWALL,
        None,
        ExposeSecurityLevel::None,
        Vec::new(),
    );
    let access = AccessListener::new(
        Arc::clone(token_storage) as _,
        Arc::clone(&services.access_decision_manager) as _,
        Arc::new(access_map()),
        false,
    )?;
    let exception = ExceptionListener::new(
        Arc::clone(token_storage) as _,
        Arc::new(AuthenticationTrustResolver::default()),
        Arc::clone(&services.http_utils),
        FIREWALL,
        ExceptionListenerOptions {
            stateless: true,
            ..ExceptionListenerOptions::default()
        },
    );
    Ok(FirewallListeners {
        authentication: vec![
            Arc::new(AuthenticatorManagerListener::new(Arc::new(manager))),
            Arc::new(access),
        ],
        exception: Some(exception),
        logout: None,
    })
}

/// `ApiVoter`: a client with an access token needs the permission
/// `api_access`.
pub(super) struct ApiVoter(pub(super) Arc<RolePermissionManager>);

impl fmt::Debug for ApiVoter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiVoter").finish_non_exhaustive()
    }
}

impl Voter for ApiVoter {
    fn supports(&self, attribute: &Value, subject: &Value) -> Result<bool, Error> {
        let is_api = matches!(attribute, Value::String(name) if name.as_bytes() == b"API");
        Ok(is_api && subject.is_null())
    }

    fn vote_on_attribute(
        &self,
        _: &Value,
        _: &Value,
        token: &TokenRef,
        _: Option<&mut Vote>,
    ) -> Result<bool, Error> {
        let user = token.get_user();
        let Some(user) = user.as_ref().and_then(User::of) else {
            return Ok(false);
        };
        if !token.has_attribute(TOKEN_ATTRIBUTE) {
            return Ok(true);
        }
        self.0.has(user, "api_access").map_err(Error::thrown)
    }
}

impl VoterInterface for ApiVoter {
    fn vote(
        &self,
        token: &TokenRef,
        subject: &Value,
        attributes: &[Value],
        vote: Option<&mut Vote>,
    ) -> Result<i32, Error> {
        voter::vote(self, token, subject, attributes, vote)
    }

    fn name(&self) -> String {
        "App\\Voter\\ApiVoter".to_owned()
    }
}
