//! `src/EventSubscriber/ExternalUserPasswordLoginSubscriber.php`: a user of
//! LDAP or SAML has no password in the database.

use symfony_event_dispatcher::{EventDispatcherInterface, Listener};
use symfony_http_kernel::exception::Throwable;
use symfony_ldap::security::ldap_badge::{CLASS as LDAP_BADGE, LdapBadge};
use symfony_security_core::Error;
use symfony_security_core::exception::Class;
use symfony_security_http::authenticator::passport::badge::BadgeInterface as _;
use symfony_security_http::authenticator::passport::credentials::password_credentials::CLASS as PASSWORD;
use symfony_security_http::event::CheckPassportEvent;

use crate::error::throwable;
use crate::user::User;
use crate::user::external::AUTH_LDAP;

/// After the listeners that check a password.
const PRIORITY: i64 = -10;

/// Adds the listener.
///
/// # Errors
///
/// The dispatcher refuses the listener.
pub(super) fn register(dispatcher: &dyn EventDispatcherInterface) -> Result<(), Throwable> {
    let name = CheckPassportEvent::CLASS;
    let listener = Listener::closure(|event, _, _| match event.downcast_mut() {
        Some(event) => check_passport(event).map_err(|error| Box::new(error) as _),
        None => Ok(()),
    });
    dispatcher
        .add_listener(name, listener, PRIORITY)
        .map_err(throwable)
}

/// `onCheckPassport($event)`.
fn check_passport(event: &mut CheckPassportEvent) -> Result<(), Throwable> {
    let passport = event.get_passport();
    if !passport.has_badge(PASSWORD) {
        return Ok(());
    }
    let reference = passport.get_user().map_err(throwable)?;
    let Some(user) = User::of(&reference).filter(|user| !user.is_internal()) else {
        return Ok(());
    };
    let badge = passport.badge::<LdapBadge>(LDAP_BADGE);
    if user.auth() == Some(AUTH_LDAP) && badge.is_some_and(|badge| badge.is_resolved()) {
        return Ok(());
    }
    let message = "The presented password is invalid.";
    Err(throwable(Error::new(Class::BadCredentials, message)))
}
