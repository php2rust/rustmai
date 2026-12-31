//! A port of [`LoginAlertsBundle`](https://github.com/6801318d8d/LoginAlertsBundle).
//!
//! Sends a message to a server with `ntfy` when a sign-in fails.
//! `LOGIN_ALERTS_NTFY_URL`, `_TOPIC`, `_TOKEN` and `_ICON` are its settings.

mod counter;
mod ntfy;

use std::sync::Arc;

use kimai_rs::cache;
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::security::two_factor::TwoFactorFailureEvent;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::ip_utils::is_private_ip;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::authenticator::passport::badge::{UserBadge, user_badge};
use symfony_security_http::event::login_failure_event::LoginFailureEvent;

use crate::ntfy::{Alert, Kind, Server};

/// `LoginFailureEvent::class`.
const LOGIN_FAILURE: &str = "Symfony\\Component\\Security\\Http\\Event\\LoginFailureEvent";
/// The name of the pool with the numbers of the attempts.
const POOL: &str = "login_alerts";
/// `NOTIFY_AT`: only these attempts send a message.
const NOTIFY_AT: [i64; 4] = [1, 5, 20, 100];
/// The length of the name of the client.
const CLIENT_LENGTH: usize = 100;

fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// `send($kind, $user, $request, $title, $message, $extra)`. The user gets the
/// usual answer also when the message cannot be sent.
fn send(
    services: &Services,
    kind: Kind,
    user: String,
    request: &RequestHandle,
) -> Result<(), Throwable> {
    let Some(server) = Server::from_environment() else {
        tracing::warn!("login_alerts: LOGIN_ALERTS_NTFY_URL not set");
        return Ok(());
    };
    let address = request.with_mut(Request::get_client_ip);
    let address = address
        .map_err(throwable)?
        .map_or_default(|address| address.to_string_lossy().into_owned());
    let pool = cache::pool(&services.config().data_dir, POOL)?;
    let attempts = counter::count(&pool, kind.name(), &user, &address).unwrap_or(1);
    if !NOTIFY_AT.contains(&attempts) {
        return Ok(());
    }
    let client = request.with(|request| request.headers().get("User-Agent", None));
    let client = client.map_or_default(|client| client.to_string_lossy().into_owned());
    let alert = Alert {
        kind,
        user,
        is_local: !address.is_empty() && is_private_ip(&address).unwrap_or(false),
        address,
        client: client.chars().take(CLIENT_LENGTH).collect(),
        attempts,
    };
    if let Err(error) = server.send(&alert) {
        tracing::warn!("login_alerts: ntfy notification failed: {error}");
    }
    Ok(())
}

/// `onLoginFailure($event)`.
fn on_login_failure(services: &Services, event: &mut LoginFailureEvent) -> Result<(), Throwable> {
    let request = event.get_request().clone();
    let name = request.with(|request| request.request().get("_username", Value::from("")));
    let mut user = text(&name.map_err(throwable)?);
    if user.is_empty()
        && let Some(passport) = event.get_passport()
        && let Some(badge) = passport.badge::<UserBadge>(user_badge::CLASS)
    {
        user = badge.get_user_identifier().map_err(throwable)?;
    }
    let reason = event.get_exception().message_key();
    send(services, Kind::Password { reason }, user, &request)
}

/// `onTwoFactorFailure($event)`.
fn on_two_factor_failure(
    services: &Services,
    event: &mut TwoFactorFailureEvent,
) -> Result<(), Throwable> {
    send(
        services,
        Kind::TwoFactor,
        event.user.clone(),
        &event.request,
    )
}

/// The plugin.
pub struct LoginAlerts;

impl Plugin for LoginAlerts {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "LoginAlertsBundle",
            name: "Login alerts",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(services, dispatcher, LOGIN_FAILURE, 0, on_login_failure)?;
        let name = TwoFactorFailureEvent::NAME;
        listen(services, dispatcher, name, 0, on_two_factor_failure)
    }
}
