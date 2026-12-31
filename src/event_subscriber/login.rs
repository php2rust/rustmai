//! `LastLoginSubscriber`, `ProfileSubscriber` and `LogoutSubscriber`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::event::{LoginSuccessEvent, LogoutEvent};

use super::listen;
use crate::cache;
use crate::constants::{COOKIE_PROFILE, PROFILE_MOBILE, SESSION_PROFILE};
use crate::error::throwable;
use crate::services::Services;
use crate::user::User;

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    register_login(services, dispatcher)?;
    listen(services, dispatcher, LogoutEvent::CLASS, 0, clear_sessions)
}

/// Adds the listeners for a successful login. Each firewall has them.
///
/// # Errors
///
/// The dispatcher refuses a listener.
pub fn register_login(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let name = LoginSuccessEvent::CLASS;
    listen(services, dispatcher, name, 0, save_last_login)?;
    listen(services, dispatcher, name, 0, save_profile)
}

/// Keeps the kind of the display, which a script put in a cookie, in the
/// session.
fn save_profile(_: &Services, event: &mut LoginSuccessEvent) -> Result<(), Throwable> {
    event.get_request().with_mut(|request| {
        if request
            .attributes()
            .get("_stateless", Value::Null)
            .is_truthy()
        {
            return Ok(());
        }
        let profile = request.cookies().all().get(&Key::from(COOKIE_PROFILE));
        let profile = profile.and_then(Value::to_php_string).unwrap_or_default();
        let session = request.get_session().map_err(throwable)?;
        if profile.as_bytes() == PROFILE_MOBILE.as_bytes() {
            session.set(SESSION_PROFILE, Value::String(profile))
        } else {
            session.remove(SESSION_PROFILE).map(drop)
        }
        .map_err(throwable)
    })
}

/// Saves the time of the login.
fn save_last_login(services: &Services, event: &mut LoginSuccessEvent) -> Result<(), Throwable> {
    let user = event.get_user().map_err(throwable)?;
    match User::of(&user) {
        Some(user) => user
            .update_last_login(&services.database)
            .map_err(throwable),
        None => Ok(()),
    }
}

/// Deletes the sessions and the counts that are too old.
fn clear_sessions(services: &Services, _: &mut LogoutEvent) -> Result<(), Throwable> {
    cache::clear_old(&services.config().data_dir)?;
    let now = DateTimeImmutable::now().get_timestamp();
    let sql = "DELETE FROM kimai2_sessions WHERE lifetime < ?";
    services
        .database
        .execute(sql, &php_array![now])
        .map(drop)
        .map_err(throwable)
}
