//! `src/Ldap`: users of a directory sign in with the form of the login page.
//! The authenticator is `LdapAuthenticator` of `symfony-ldap`, which does the
//! same as that of Kimai.

pub mod connection;
mod manager;

use std::sync::Arc;

use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_ldap::security::ldap_badge::{CLASS as LDAP_BADGE, LdapBadge};
use symfony_security_core::Error;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::authenticator::passport::badge::BadgeInterface as _;
use symfony_security_http::authenticator::passport::credentials::password_credentials::{
    CLASS as PASSWORD, PasswordCredentials,
};
use symfony_security_http::event::CheckPassportEvent;

use self::manager::LdapFailure;
pub use self::manager::LdapManager;
use crate::controller::locale;
use crate::doctrine::mapping::USER;
use crate::error::{message, throwable};
use crate::event_subscriber::listen;
use crate::services::Services;
use crate::user::User;
use crate::user::external::{AUTH_LDAP, load, replace_user, sanitize, store};

/// `LdapUserProvider`: the users that are in the directory and not in the
/// database. They are not stored before they have signed in.
#[derive(Debug)]
pub struct LdapUserProvider(pub Arc<LdapManager>);

impl UserProviderInterface for LdapUserProvider {
    fn refresh_user(&self, user: &UserRef) -> Result<UserRef, Error> {
        // The database has each user that has signed in.
        let username = user.get_user_identifier();
        let message = format!("Account \"{username}\" is not a registered LDAP user.");
        Err(Error::new(Class::UnsupportedUser, message))
    }

    fn supports_class(&self, class: &str) -> bool {
        class == USER
    }

    fn load_user_by_identifier(&self, identifier: &str) -> Result<UserRef, Error> {
        let failed = |failure: LdapFailure| Error::thrown(failure.into_thrown());
        let Some(entry) = self.0.find_entry(identifier).map_err(failed)? else {
            tracing::debug!("User {identifier} not found on LDAP");
            return Err(Error::new(
                Class::UserNotFound(Some(identifier.to_owned())),
                format!("User \"{identifier}\" not found"),
            ));
        };
        tracing::debug!("User {identifier} found on LDAP");
        let user = self.0.new_user(&entry).map_err(failed)?;
        let user = User::from_entity(&user).map_err(Error::thrown)?;
        Ok(Arc::new(user))
    }
}

/// What the check of a password needs.
struct Credentials {
    services: Arc<Services>,
    manager: Arc<LdapManager>,
}

/// `LdapCredentialsSubscriber`. The listener has to come before the one that
/// compares the password with the database.
///
/// # Errors
///
/// The dispatcher refuses a listener.
pub fn register(
    services: &Arc<Services>,
    manager: &Arc<LdapManager>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let credentials = Arc::new(Credentials {
        services: Arc::clone(services),
        manager: Arc::clone(manager),
    });
    let name = CheckPassportEvent::CLASS;
    listen(&credentials, dispatcher, name, 0, check_password)
}

fn refused(message: &str) -> Throwable {
    throwable(Error::new(Class::BadCredentials, message))
}

/// `onCheckPassport($event)`.
fn check_password(context: &Credentials, event: &mut CheckPassportEvent) -> Result<(), Throwable> {
    let passport = event.get_passport();
    let Some(badge) = passport.badge::<LdapBadge>(LDAP_BADGE) else {
        return Ok(());
    };
    if badge.is_resolved() {
        return Ok(());
    }
    let Some(credentials) = passport.badge::<PasswordCredentials>(PASSWORD) else {
        return Err(message(
            "LDAP authentication requires a passport containing a user and password credentials",
        ));
    };
    if credentials.is_resolved() {
        return Err(message(
            "LDAP authentication password verification cannot be completed because something else has already resolved the PasswordCredentials.",
        ));
    }
    let password = credentials.get_password().map_err(throwable)?;
    if password.is_empty() {
        return Err(refused("The presented password cannot be empty."));
    }
    let reference = passport.get_user().map_err(throwable)?;
    badge.mark_resolved();
    let Some(user) = User::of(&reference) else {
        return Err(refused("The presented user needs to be a Kimai user."));
    };
    if !context.manager.is_password_of(user.username(), &password) {
        // A user of the database can have a password there.
        return if user.auth() == Some(AUTH_LDAP) {
            Err(refused("The presented password is invalid."))
        } else {
            Ok(())
        };
    }

    let user = signed_in(context, user)?;
    replace_user(passport, user).map_err(throwable)?;
    credentials.mark_resolved();
    Ok(())
}

/// Stores the user with the values of the directory.
fn signed_in(context: &Credentials, user: &User) -> Result<UserRef, Throwable> {
    let Credentials { services, manager } = context;
    let failed = |failure| match failure {
        LdapFailure::Driver(error) => {
            tracing::warn!("{error}");
            refused("Fetching user data/roles failed, probably DN is expired.")
        }
        LdapFailure::Other(thrown) => throwable(thrown),
    };
    let request = services
        .request_stack
        .get_main_request()
        .ok_or_else(|| message("There is no request."))?;
    let guest = User::guest(&locale(&request));
    let service = services.user_service(&request, &guest)?;
    let stored = load(&services.database, user).map_err(throwable)?;
    let entity = if let Some(entity) = stored {
        entity
    } else {
        let entry = manager.find_entry(user.username()).map_err(failed)?;
        let entry = entry.ok_or_else(|| refused("The user does not exist."))?;
        let entity = manager.new_user(&entry).map_err(failed)?;
        service.prepare(&entity).map_err(throwable)?;
        entity
    };
    // The values of the directory win over the default settings.
    manager.update(&entity).map_err(failed)?;
    sanitize(service.validator(), &entity).map_err(throwable)?;
    store(&service, &services.configuration, &entity, "LDAP").map_err(throwable)
}
