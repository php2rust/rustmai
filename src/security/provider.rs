//! The user provider `kimai_internal`, `src/Security/KimaiUserProvider.php`
//! and `src/Security/UserChecker.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::php_array;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;
use symfony_security_core::user::chain_user_provider::ChainUserProvider;
use symfony_security_core::user::password_upgrader_interface::PasswordUpgraderInterface;
use symfony_security_core::user::user_checker_interface::UserCheckerInterface;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;

use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::USER;
use crate::ldap::{LdapManager, LdapUserProvider};
use crate::services::Services;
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
    fn as_password_upgrader(&self) -> Option<&dyn PasswordUpgraderInterface> {
        Some(self)
    }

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

impl PasswordUpgraderInterface for UserProvider {
    /// `upgradePassword($user, $newHashedPassword)`: an old hash becomes a new
    /// one at a sign-in.
    fn upgrade_password(&self, user: &UserRef, new_hashed_password: &str) -> Result<(), Error> {
        let Some(user) = User::of(user).filter(|user| user.is_internal()) else {
            return Ok(());
        };
        let parameters = php_array![new_hashed_password, user.id()];
        let sql = "UPDATE kimai2_users SET password = ? WHERE id = ?";
        match self.database.execute(sql, &parameters) {
            Ok(_) => user.set_password(new_hashed_password),
            // The old hash is still valid, so the sign-in goes on.
            Err(error) => tracing::warn!(%error, "no new hash for a password"),
        }
        Ok(())
    }
}

/// `KimaiUserProvider`: the users of the database, and those of the directory
/// if there is one.
pub fn chain(
    services: &Services,
    directory: Option<Arc<LdapManager>>,
) -> Arc<dyn UserProviderInterface> {
    let configuration = services.configuration.clone();
    let internal = UserProvider::new(Arc::clone(&services.database), configuration);
    match directory {
        Some(directory) => Arc::new(ChainUserProvider::new([
            Arc::new(internal) as Arc<dyn UserProviderInterface>,
            Arc::new(LdapUserProvider(directory)),
        ])),
        None => Arc::new(internal),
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
