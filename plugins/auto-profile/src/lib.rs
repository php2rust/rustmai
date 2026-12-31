//! A port of [`AutoProfileBundle`](https://github.com/TheFehr/kimai-auto-profile-bundle).
//!
//! The lists have the display for a telephone when the window is small.

use std::sync::Arc;

use kimai_rs::constants::{PROFILE_DESKTOP, PROFILE_MOBILE, SESSION_PROFILE};
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Key, Value};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use twig::Error;

/// The cookie that the script writes.
const COOKIE: &str = "kimai_vp";
/// The script that compares the width of the window with the cookie.
const SCRIPT: &str = include_str!("sync.js");

/// `onRequest($event)`: the session gets the display of the cookie.
fn use_profile(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    event.get_request().with_mut(|request| {
        let is_stateless = request.attributes().get("_stateless", Value::Null);
        if is_stateless.is_truthy() || !request.has_session(false) {
            return Ok(());
        }
        let wanted = match request.cookies().all().get(&Key::from(COOKIE)) {
            Some(Value::String(profile)) => profile.clone(),
            _ => return Ok(()),
        };
        let is_mobile = wanted.as_bytes() == PROFILE_MOBILE.as_bytes();
        if !is_mobile && wanted.as_bytes() != PROFILE_DESKTOP.as_bytes() {
            return Ok(());
        }
        let session = request.get_session().map_err(throwable)?;
        let stored = session.get(SESSION_PROFILE, Value::Null);
        let was_mobile = matches!(
            stored.map_err(throwable)?,
            Value::String(profile) if profile.as_bytes() == PROFILE_MOBILE.as_bytes()
        );
        match (was_mobile, is_mobile) {
            (false, true) => session.set(SESSION_PROFILE, Value::String(wanted)),
            (true, false) => session.remove(SESSION_PROFILE).map(drop),
            _ => Ok(()),
        }
        .map_err(throwable)
    })
}

/// The plugin.
pub struct AutoProfile;

impl Plugin for AutoProfile {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AutoProfileBundle",
            name: "AutoProfileBundle",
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
        listen(services, dispatcher, KernelEvents::REQUEST, 0, use_profile)
    }

    fn content(&self, place: Place, _: &PageView<'_>) -> Result<String, Error> {
        Ok(if place == Place::Javascript {
            format!("<script type=\"text/javascript\">\n{SCRIPT}</script>")
        } else {
            String::new()
        })
    }
}
