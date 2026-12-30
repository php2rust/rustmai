//! `LastLoginSubscriber` and `LogoutSubscriber`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::php_array;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::event::{LoginSuccessEvent, LogoutEvent};

use super::listen;
use crate::error::throwable;
use crate::services::Services;
use crate::user::User;

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    listen(
        services,
        dispatcher,
        LoginSuccessEvent::CLASS,
        0,
        save_last_login,
    )?;
    listen(services, dispatcher, LogoutEvent::CLASS, 0, clear_sessions)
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

/// Deletes the sessions that are too old.
fn clear_sessions(services: &Services, _: &mut LogoutEvent) -> Result<(), Throwable> {
    let now = DateTimeImmutable::now().get_timestamp();
    let sql = "DELETE FROM kimai2_sessions WHERE lifetime < ?";
    services
        .database
        .execute(sql, &php_array![now])
        .map(drop)
        .map_err(throwable)
}
