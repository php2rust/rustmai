//! The user provider `kimai_internal`, and `src/Security/UserChecker.php`.

use std::sync::Arc;

use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;
use symfony_security_core::user::user_checker_interface::UserCheckerInterface;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;

use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::USER;
use crate::user::User;

/// Reads the users from the database.
pub struct UserProvider {
    database: Arc<RequestDatabase>,
    configuration: SystemConfiguration,
}

impl UserProvider {
    /// The provider for the database and the settings of a request.
    pub const fn new(database: Arc<RequestDatabase>, configuration: SystemConfiguration) -> Self {
        Self {
            database,
            configuration,
        }
    }
}

impl UserProviderInterface for UserProvider {
    fn refresh_user(&self, user: &UserRef) -> Result<UserRef, Error> {
        if User::of(user).is_none() {
            return Err(Error::new(
                Class::UnsupportedUser,
                format!("Instances of \"{}\" are not supported.", user.class()),
            ));
        }
        self.load_user_by_identifier(&user.get_user_identifier())
    }

    fn supports_class(&self, class: &str) -> bool {
        class == USER
    }

    fn load_user_by_identifier(&self, identifier: &str) -> Result<UserRef, Error> {
        match User::find(&self.database, identifier).map_err(Error::thrown)? {
            Some(user) => Ok(Arc::new(user.with_default_preferences(&self.configuration))),
            None => Err(Error::new(
                Class::UserNotFound(Some(identifier.to_owned())),
                format!("User \"{identifier}\" not found."),
            )),
        }
    }
}

/// Refuses the users that are not enabled.
pub struct UserChecker;

impl UserChecker {
    fn check(user: &UserRef) -> Result<(), Error> {
        match User::of(user) {
            Some(user) if !user.is_enabled() => {
                Err(Error::new(Class::Disabled, "User account is disabled."))
            }
            _ => Ok(()),
        }
    }
}

impl UserCheckerInterface for UserChecker {
    fn check_pre_auth(&self, user: &UserRef) -> Result<(), Error> {
        Self::check(user)
    }

    fn check_post_auth(&self, user: &UserRef, _: Option<&TokenRef>) -> Result<(), Error> {
        Self::check(user)
    }
}
