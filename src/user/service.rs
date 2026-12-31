//! `src/User/UserService.php`: creates and changes users.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_password_hasher::hasher::password_hasher_factory_interface::{
    HasherSubject, PasswordHasherFactoryInterface as _,
};
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use super::entity::{WORK_CONTRACT_TYPE, add_preference, is_internal, preference, set_preference};
use super::{default_language, default_preferences, default_timezone, language_of};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id_of, read_text, text, write};
use crate::doctrine::mapping::USER;
use crate::mail::notification::{Change, SecurityNotificationMailer};
use crate::plugin::{Kind, Moment, Subject};
use crate::repository::user as repository;
use crate::security::password_hashers;
use crate::validator::{SaveError, check_groups};
use crate::working_time::mode::NONE;

/// The preferences of `WorkContractPreferenceSubscriber` that each new user
/// has.
pub(super) const WORK_CONTRACT: [(&str, Option<&str>); 12] = [
    (WORK_CONTRACT_TYPE, Some(NONE)),
    ("work_monday", Some("0")),
    ("work_tuesday", Some("0")),
    ("work_wednesday", Some("0")),
    ("work_thursday", Some("0")),
    ("work_friday", Some("0")),
    ("work_saturday", Some("0")),
    ("work_sunday", Some("0")),
    ("public_holiday_group", None),
    ("holidays", Some("0")),
    ("work_start_day", None),
    ("work_last_day", None),
];

/// `UserService`.
pub struct UserService {
    database: Arc<RequestDatabase>,
    validator: Arc<RecursiveValidator>,
    configuration: SystemConfiguration,
    notifications: Arc<SecurityNotificationMailer>,
}

impl UserService {
    /// The service with the rules for the user of a request.
    pub const fn new(
        database: Arc<RequestDatabase>,
        validator: Arc<RecursiveValidator>,
        configuration: SystemConfiguration,
        notifications: Arc<SecurityNotificationMailer>,
    ) -> Self {
        Self {
            database,
            validator,
            configuration,
            notifications,
        }
    }

    /// `createNewUser()`: a user with the default settings, which is not
    /// stored.
    ///
    /// # Errors
    ///
    /// The entity cannot be made.
    pub fn create(&self) -> Result<Object, Thrown> {
        let user = construct(USER, &[])?;
        self.prepare(&user)?;
        Ok(user)
    }

    /// `prepareNewUser($user)`: the default settings.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn prepare(&self, user: &Object) -> Result<(), Thrown> {
        write(user, "enabled", Value::Bool(true))?;
        write(user, "roles", Value::Array(PhpArray::new()))?;
        let configured = |name: &str| text(&self.configuration.find(name));
        let language = configured("defaults.user.language").unwrap_or_else(default_language);
        let locale = configured("defaults.user.locale").unwrap_or_else(|| language.clone());
        let timezone = configured("defaults.user.timezone").unwrap_or_else(default_timezone);
        let skin = configured("defaults.user.theme");
        set_preference(user, "timezone", Some(&timezone))?;
        set_preference(user, "language", Some(&language))?;
        set_preference(user, "locale", Some(&locale))?;
        set_preference(user, "skin", Some(skin.as_deref().unwrap_or("auto")))?;
        for (name, value) in WORK_CONTRACT {
            add_preference(user, name, value)?;
        }
        Subject::new(&self.database, Kind::User, user).notify(Moment::Create)
    }

    /// The validator of the request.
    pub fn validator(&self) -> &RecursiveValidator {
        &self.validator
    }

    /// `saveUser($user)`.
    ///
    /// # Errors
    ///
    /// The user breaks a rule, or the database does not take the user.
    pub fn save(&self, user: &Object) -> Result<(), SaveError> {
        let is_new = id_of(user)?.is_none();
        let groups: &[&str] = if is_new {
            &["Registration", "UserCreate"]
        } else {
            &[]
        };
        self.save_in_groups(user, groups, is_new)
    }

    /// `updateUser($user, ['PasswordUpdate'])`: stores a user with a new
    /// password, which must obey the rules.
    ///
    /// # Errors
    ///
    /// See [`Self::save`].
    pub fn update_password(&self, user: &Object) -> Result<(), SaveError> {
        self.save_in_groups(user, &["PasswordUpdate"], false)
    }

    fn save_in_groups(
        &self,
        user: &Object,
        groups: &[&str],
        is_new: bool,
    ) -> Result<(), SaveError> {
        check_groups(&self.validator, user, groups)?;
        let has_new_password = Self::hash(user, "plainPassword", "password")?;
        Self::hash(user, "plainApiToken", "apiToken")?;
        let subject = Subject::new(&self.database, Kind::User, user);
        subject.store()?;
        if has_new_password && !is_new && is_internal(user)? {
            let change = Change::Password(Object::clone(user));
            self.notifications.notify(&change);
            subject.notify(Moment::PasswordChanged)?;
        }
        Ok(())
    }

    /// `hashPassword($user)` and `hashApiToken($user)`: keeps only the hash of
    /// a password, and tells if there is one.
    fn hash(user: &Object, plain: &str, hashed: &str) -> Result<bool, Thrown> {
        let property = plain;
        let plain = read_text(user, property)?;
        write(user, property, Value::Null)?;
        if plain.is_empty() {
            return Ok(false);
        }
        let hash = password_hashers()
            .get_password_hasher(HasherSubject::name(USER))
            .and_then(|hasher| hasher.hash(&plain, None));
        let hash = hash.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        write(user, hashed, Value::from(hash))?;
        Ok(true)
    }

    /// `PrepareUserEvent` and the second `saveUser()` of `createAction()`:
    /// the user gets the preferences that are not there yet.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn store_default_preferences(&self, user: &Object) -> Result<(), Thrown> {
        add_default_preferences(&self.configuration, user)?;
        self.database.store(user)
    }
}

/// `deleteUser($delete, $replace)`.
///
/// # Errors
///
/// What a plugin or the database reports.
pub fn delete(
    database: &RequestDatabase,
    user: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    let subject = Subject::new(database, Kind::User, user).with_other(replacement);
    subject.around([Moment::Delete, Moment::DeletePost], || {
        repository::delete(database, user, replacement)
    })
}

/// `loadUserPreferences()` of `UserPreferenceSubscriber`: adds the default
/// values of the preferences that the user does not have. The database gets
/// them with the next change of the user.
///
/// # Errors
///
/// What the database reports.
pub fn add_default_preferences(
    configuration: &SystemConfiguration,
    user: &Object,
) -> Result<(), Thrown> {
    let language = language_of(user)?;
    for (name, value) in default_preferences(configuration, &language) {
        add_missing_preference(user, name, value.as_deref())?;
    }
    Ok(())
}

/// Shows or hides the preferences with the rates of the user.
pub(crate) fn show_rates(user: &Object, is_shown: bool) -> Result<(), Thrown> {
    for name in ["hourly_rate", "internal_rate"] {
        if let Some(preference) = preference(user, name)? {
            write(&preference, "enabled", is_shown.into())?;
        }
    }
    Ok(())
}

/// Adds a preference that the user does not have.
pub(super) fn add_missing_preference(
    user: &Object,
    name: &str,
    value: Option<&str>,
) -> Result<(), Thrown> {
    if preference(user, name)?.is_none() {
        add_preference(user, name, value)?;
    }
    Ok(())
}
