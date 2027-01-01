//! `src/Entity/User.php` as the security component and the pages use it, and
//! the queries of `src/Repository/UserRepository.php`.

pub mod entity;
pub mod external;
pub mod preference;
pub mod service;

use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, Thrown, Value, php_array,
};
use php2rs_doctrine_orm::collection_object;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_security_core::user::user_interface::{
    EQUATABLE_INTERFACE, EquatableInterface, PASSWORD_AUTHENTICATED_USER_INTERFACE,
    PasswordAuthenticatedUserInterface, USER_INTERFACE, UserInterface, UserRef,
};

use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{items, read, read_text, related, text, write};
use crate::doctrine::mapping::USER;
use crate::locales;
use crate::plugin::plugins;
use crate::repository::user::find_by_identifier;
use crate::twig::object::view_object;
use crate::working_time::mode::NONE;

/// `User::DEFAULT_ROLE`.
pub const ROLE_USER: &str = "ROLE_USER";
/// `User::ROLE_TEAMLEAD`.
pub const ROLE_TEAMLEAD: &str = "ROLE_TEAMLEAD";
/// `User::ROLE_ADMIN`.
pub const ROLE_ADMIN: &str = "ROLE_ADMIN";
/// `User::ROLE_SUPER_ADMIN`.
pub const ROLE_SUPER_ADMIN: &str = "ROLE_SUPER_ADMIN";
/// `User::PREFERENCE_PASSWORD_RESET`.
pub const PASSWORD_RESET: &str = "__pw_reset__";
/// `date_default_timezone_get()` of the container image of Kimai.
const DEFAULT_TIMEZONE: &str = "UTC";
/// The time in seconds before a new login changes `last_login` again.
const LAST_LOGIN_INTERVAL: i64 = 15 * 60;

/// `User::DEFAULT_FIRST_WEEKDAY`.
const DEFAULT_FIRST_WEEKDAY: &str = "monday";
/// `date_default_timezone_get()`: the time zone of the signed-in user.
fn default_timezone() -> String {
    date_default_timezone_get().get_name()
}

/// `User::DEFAULT_LANGUAGE`.
fn default_language() -> String {
    locales::DEFAULT.to_owned()
}

/// `getDefaultPreferences($user)`: the names and the values for a user with
/// this language.
fn default_preferences(
    configuration: &SystemConfiguration,
    language: &str,
) -> Vec<(&'static str, Option<String>)> {
    let configured = |name, default: &str| {
        let value = text(&configuration.find(name));
        Some(value.unwrap_or_else(|| default.to_owned()))
    };
    let fixed = |value: &str| Some(value.to_owned());
    let mut preferences = vec![
        ("hourly_rate", fixed("0")),
        ("internal_rate", None),
        (
            "timezone",
            configured("defaults.user.timezone", DEFAULT_TIMEZONE),
        ),
        (
            "language",
            configured("defaults.user.language", locales::DEFAULT),
        ),
        ("locale", fixed(language)),
        ("first_weekday", fixed(DEFAULT_FIRST_WEEKDAY)),
        ("skin", configured("defaults.user.theme", "auto")),
        ("update_browser_title", fixed("1")),
        ("calendar_initial_view", fixed("month")),
        ("login_initial_view", fixed("timesheet")),
        ("favorite_routes", fixed("")),
        ("daily_stats", fixed("")),
        ("export_decimal", fixed("")),
    ];
    let plugins = plugins().iter();
    let plugins = plugins.flat_map(|plugin| plugin.preference_values(configuration));
    preferences.extend(plugins);
    preferences
}

/// `getInitials()` of a user with this display name: two characters.
///
/// # Errors
///
/// `filter_var()` does not take the name.
pub fn initials(name: &str) -> Result<String, Thrown> {
    let is_email = filter_var(&Value::from(name), FILTER_VALIDATE_EMAIL, &Value::Null)
        .map_err(|error| Thrown::new("Error", format!("{error:?}"), 0))?;
    // "my.email@example.com" is "my email".
    let name = match name.split_once('@') {
        Some((account, _)) if is_email.is_truthy() => account.replace('.', " "),
        _ => name.to_owned(),
    };
    let initials: String = if name.contains(' ') {
        name.split(' ')
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect()
    } else {
        name.chars().take(2).collect()
    };
    Ok(initials.to_uppercase())
}

/// Who uses an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccountKind {
    Person,
    /// `isSystemAccount()`: administration, or a program that uses the API.
    System,
}

/// A user, as it was when it was read.
#[derive(Debug, Clone)]
pub struct User {
    id: i64,
    username: String,
    alias: Option<String>,
    title: Option<String>,
    avatar: Option<String>,
    color: Option<String>,
    email: String,
    /// The hash. A sign-in can change it in all copies of this user.
    password: Arc<Mutex<String>>,
    is_enabled: bool,
    kind: AccountKind,
    /// The secret of the authenticator app, if the user has one.
    totp_secret: Option<String>,
    roles: Vec<String>,
    auth: Option<String>,
    last_login: Option<i64>,
    /// A `\DateTimeImmutable`, or `null`.
    signature_date: Value,
    preferences: Vec<(String, Option<String>)>,
    /// The time zone without the default value of the system configuration.
    request_timezone: String,
}

/// The text, or `null`.
fn optional(text: Option<&str>) -> Value {
    text.map_or(Value::Null, Value::from)
}

/// The hash of a password, for all copies of a user.
fn shared(password: Option<String>) -> Arc<Mutex<String>> {
    Arc::new(Mutex::new(password.unwrap_or_default()))
}

/// The names and the values of the stored preferences of a `User` entity.
fn preferences_of(entity: &Object) -> Result<Vec<(String, Option<String>)>, Thrown> {
    let preferences = preference_objects(entity)?;
    let value = |(name, item): (String, Object)| Ok((name, text(&read(&item, "value")?)));
    preferences.into_iter().map(value).collect()
}

/// The names and the entities of the preferences.
fn preference_objects(entity: &Object) -> Result<Vec<(String, Object)>, Thrown> {
    let mut preferences = Vec::new();
    let collection = read(entity, "preferences")?;
    for item in run_now(collection_object::get_values(&collection))? {
        if let Value::Object(item) = item
            && let Some(name) = text(&read(&item, "name")?)
        {
            preferences.push((name, item));
        }
    }
    Ok(preferences)
}

/// `getFormattedHoliday($holidays)`: a number of days as a multiple of 0.5.
pub(crate) fn half_days(days: &str) -> f64 {
    if !is_numeric(days.as_bytes()) {
        return 0.0;
    }
    (to_float(&days.into()) * 2.0).round() / 2.0
}

/// `getPreferenceValue($name)` of a `User` entity; `None` for one that is not
/// stored.
///
/// # Errors
///
/// What the database reports.
pub fn preference_of(entity: &Object, name: &str) -> Result<Option<String>, Thrown> {
    let preferences = preferences_of(entity)?;
    let found = preferences.into_iter().find(|(known, _)| known == name);
    Ok(found.and_then(|(_, value)| value))
}

/// The preferences that `getVisiblePreferences()` does not give.
const HIDDEN_PREFERENCES: [&str; 9] = [
    "timezone",
    "locale",
    "language",
    "skin",
    "calendar_initial_view",
    "login_initial_view",
    "update_browser_title",
    "daily_stats",
    "export_decimal",
];

/// `getVisiblePreferences()` of a `User` entity: the names and the values.
///
/// # Errors
///
/// What the database reports.
pub fn visible_preferences_of(entity: &Object) -> Result<Vec<(String, Option<String>)>, Thrown> {
    let mut preferences = Vec::new();
    for (name, preference) in preference_objects(entity)? {
        let is_hidden = name.starts_with('_') || HIDDEN_PREFERENCES.contains(&name.as_str());
        if !is_hidden && read(&preference, "enabled")?.is_truthy() {
            preferences.push((name, text(&read(&preference, "value")?)));
        }
    }
    Ok(preferences)
}

/// `getPreferenceDate()`: midnight of a day; `None` for a text that is not a
/// day.
///
/// # Errors
///
/// The time zone does not exist.
fn midnight(day: &str, timezone: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    let zone = DateTimeZone::new(timezone).map_err(|error| thrown(&error))?;
    let text = format!("{day} 00:00:00");
    Ok(DateTimeImmutable::create_from_format("Y-m-d h:i:s", &text, Some(&zone)).ok())
}

/// `getTimezone()` of a `User` entity. A user without a time zone gets that of
/// the signed-in user.
///
/// # Errors
///
/// What the database reports.
pub fn timezone_of(entity: &Object) -> Result<String, Thrown> {
    let stored = preference_of(entity, "timezone")?;
    Ok(stored.unwrap_or_else(default_timezone))
}

/// `getLanguage()` of a `User` entity.
///
/// # Errors
///
/// What the database reports.
pub fn language_of(entity: &Object) -> Result<String, Thrown> {
    let stored = preference_of(entity, "language")?;
    Ok(stored.unwrap_or_else(default_language))
}

/// `getTeams()` of a `User` entity.
///
/// # Errors
///
/// What the database reports.
pub fn teams_of(entity: &Object) -> Result<Vec<Object>, Thrown> {
    let mut teams = Vec::new();
    for membership in items(entity, "memberships")? {
        teams.extend(related(&membership, "team")?);
    }
    Ok(teams)
}

/// `getDisplayName()`: the alias, or else the user name. `empty()` is also
/// true for the alias "0".
fn display_name<'a>(alias: Option<&'a str>, username: &'a str) -> &'a str {
    alias
        .filter(|alias| !["", "0"].contains(alias))
        .unwrap_or(username)
}

/// The names in the property `roles` of a `User` entity.
///
/// # Errors
///
/// The entity has no such property.
pub fn stored_roles(entity: &Object) -> Result<Vec<String>, Thrown> {
    Ok(match read(entity, "roles")? {
        Value::Array(roles) => roles.values().filter_map(text).collect(),
        _ => Vec::new(),
    })
}

/// `getRoles()` of a `User` entity: these names, with the role that each user
/// has.
///
/// # Errors
///
/// The entity has no such property.
pub fn roles_of(entity: &Object) -> Result<Vec<String>, Thrown> {
    let mut roles: Vec<String> = Vec::new();
    for role in stored_roles(entity)?
        .into_iter()
        .chain([ROLE_USER.to_owned()])
    {
        if !roles.contains(&role) {
            roles.push(role);
        }
    }
    Ok(roles)
}

/// `hasRole($role)` of a `User` entity.
///
/// # Errors
///
/// The entity has no roles.
pub fn has_role(entity: &Object, role: &str) -> Result<bool, Thrown> {
    let role = role.to_ascii_uppercase();
    let roles = stored_roles(entity)?;
    Ok(role == ROLE_USER || roles.contains(&role))
}

/// `removeRole($role)` of a `User` entity.
///
/// # Errors
///
/// The entity has no roles.
pub fn remove_role(entity: &Object, role: &str) -> Result<(), Thrown> {
    let role = role.to_ascii_uppercase();
    let mut roles = stored_roles(entity)?;
    if let Some(position) = roles.iter().position(|known| *known == role) {
        roles.remove(position);
        let roles = roles.into_iter().map(Value::from);
        write(entity, "roles", Value::Array(PhpArray::list(roles)))?;
    }
    Ok(())
}

/// `getDisplayName()` of a `User` entity.
///
/// # Errors
///
/// What the database reports.
pub fn display_name_of(entity: &Object) -> Result<String, Thrown> {
    let (alias, username) = (read_text(entity, "alias")?, read_text(entity, "username")?);
    Ok(display_name(Some(&alias), &username).to_owned())
}

impl User {
    /// Reads a `User` entity and its preferences.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn from_entity(entity: &Object) -> Result<Self, Thrown> {
        let string = |property| Ok::<_, Thrown>(text(&read(entity, property)?));
        let roles = match read(entity, "roles")? {
            Value::Array(roles) => roles.values().filter_map(text).collect(),
            _ => Vec::new(),
        };
        let preferences = preferences_of(entity)?;
        Ok(Self {
            id: match read(entity, "id")? {
                Value::Int(id) => id,
                // A new user is not the one of any other id.
                Value::Null => 0,
                _ => return Err(Thrown::new("LogicException", "The user has no id.", 0)),
            },
            username: string("username")?.unwrap_or_default(),
            alias: string("alias")?,
            title: string("title")?,
            avatar: string("avatar")?,
            color: string("color")?,
            email: string("email")?.unwrap_or_default(),
            password: shared(string("password")?),
            is_enabled: read(entity, "enabled")?.is_truthy(),
            kind: if read(entity, "systemAccount")?.is_truthy() {
                AccountKind::System
            } else {
                AccountKind::Person
            },
            totp_secret: if read(entity, "totpEnabled")?.is_truthy() {
                Some(string("totpSecret")?.unwrap_or_default())
            } else {
                None
            },
            roles,
            auth: string("auth")?,
            last_login: date_of(&read(entity, "lastLogin")?).map(|date| date.get_timestamp()),
            signature_date: read(entity, "signatureDate")?,
            request_timezone: timezone_of(entity)?,
            preferences,
        })
    }

    /// Nobody: a form and its rules for a page that needs no login. The dates
    /// and the numbers have the locale of the page.
    pub fn guest(locale: &str) -> Self {
        let preference = |name: &str| (name.to_owned(), Some(locale.to_owned()));
        Self {
            id: 0,
            username: String::new(),
            alias: None,
            title: None,
            avatar: None,
            color: None,
            email: String::new(),
            password: shared(None),
            is_enabled: false,
            kind: AccountKind::Person,
            totp_secret: None,
            roles: Vec::new(),
            auth: None,
            last_login: None,
            signature_date: Value::Null,
            preferences: vec![preference("language"), preference("locale")],
            request_timezone: default_timezone(),
        }
    }

    /// `loadUserByIdentifier($identifier)`: the user with this name or e-mail
    /// address, if there is one.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn find(database: &RequestDatabase, identifier: &str) -> Result<Option<Self>, Thrown> {
        let user = find_by_identifier(database.manager()?, identifier)?;
        user.as_ref().map(Self::from_entity).transpose()
    }

    /// `__unserialize($data)`: the user as the session has it. The
    /// preferences are not in the session.
    ///
    /// # Errors
    ///
    /// The data is not of a user.
    pub fn from_session(data: &PhpArray) -> Result<Self, Thrown> {
        let field = |name: &str| data.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
        let Value::Int(id) = field("id") else {
            return Err(Thrown::new(
                "UnexpectedValueException",
                "The user has no id.",
                0,
            ));
        };
        Ok(Self {
            id,
            username: text(&field("username")).unwrap_or_default(),
            alias: None,
            title: None,
            avatar: None,
            color: None,
            email: text(&field("email")).unwrap_or_default(),
            password: shared(text(&field("password"))),
            is_enabled: field("enabled").is_truthy(),
            kind: AccountKind::Person,
            totp_secret: None,
            roles: Vec::new(),
            auth: None,
            last_login: None,
            signature_date: field("signatureDate"),
            preferences: Vec::new(),
            request_timezone: default_timezone(),
        })
    }

    /// The application's user of a token.
    pub fn of(user: &UserRef) -> Option<&Self> {
        let object: &dyn PhpObject = &**user;
        object.downcast_ref::<Self>()
    }

    /// `UserPreferenceSubscriber`: the values of the preferences that are not
    /// stored.
    #[must_use]
    pub fn with_default_preferences(mut self, configuration: &SystemConfiguration) -> Self {
        for (name, value) in default_preferences(configuration, self.language()) {
            if !self.has_preference(name) {
                self.preferences.push((name.to_owned(), value));
            }
        }
        self
    }

    fn has_preference(&self, name: &str) -> bool {
        self.preferences.iter().any(|(known, _)| known == name)
    }

    /// `getPreferences()`.
    fn preferences(&self) -> Value {
        let preferences = self.preferences.iter().map(|(name, value)| {
            let methods = [
                ("getName", Value::from(name.as_str())),
                ("getValue", optional(value.as_deref())),
            ];
            view_object("App\\Entity\\UserPreference", methods)
        });
        Value::Array(PhpArray::list(preferences))
    }

    /// `getId()`.
    pub const fn id(&self) -> i64 {
        self.id
    }

    /// `getEmail()`.
    #[must_use]
    pub fn email(&self) -> &str {
        &self.email
    }

    /// `getUserIdentifier()`.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// `getDisplayName()`: the alias, or else the user name.
    pub fn display_name(&self) -> &str {
        display_name(self.alias.as_deref(), &self.username)
    }

    fn has_role(&self, role: &str) -> bool {
        role == ROLE_USER || self.roles.iter().any(|known| known == role)
    }

    /// `isAdmin()`: only the role itself, not a higher one.
    pub fn is_admin(&self) -> bool {
        self.has_role(ROLE_ADMIN)
    }

    /// `isSuperAdmin()`.
    pub fn is_super_admin(&self) -> bool {
        self.has_role(ROLE_SUPER_ADMIN)
    }

    /// `hasTeamleadRole()`: only the role itself, not a higher one.
    pub fn is_teamlead(&self) -> bool {
        self.has_role(ROLE_TEAMLEAD)
    }

    /// `isRegularUserOnly()`: the user has no role that gives more rights.
    pub fn has_only_default_role(&self) -> bool {
        self.roles.iter().all(|role| role == ROLE_USER)
    }

    /// `isSystemAccount()`.
    pub fn is_system_account(&self) -> bool {
        self.kind == AccountKind::System
    }

    /// `canAssignRole($role)`: a role that this user can give to a user.
    pub fn can_assign_role(&self, role: &str) -> bool {
        let is_admin = self.is_admin() || self.is_super_admin();
        match role.to_uppercase().as_str() {
            ROLE_SUPER_ADMIN => self.is_super_admin(),
            ROLE_ADMIN => is_admin,
            ROLE_TEAMLEAD => is_admin || self.has_role(ROLE_TEAMLEAD),
            _ => true,
        }
    }

    /// `getPassword()`.
    pub fn password(&self) -> String {
        let password = self.password.lock();
        password.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// `setPassword($password)`, for the hash. The session gets it too.
    pub fn set_password(&self, password: &str) {
        let mut stored = self.password.lock().unwrap_or_else(PoisonError::into_inner);
        password.clone_into(&mut stored);
    }

    /// `getAuth()`.
    pub fn auth(&self) -> Option<&str> {
        self.auth.as_deref()
    }

    /// `isInternalUser()`: the password is in the database.
    pub fn is_internal(&self) -> bool {
        self.auth.as_deref().is_none_or(|auth| auth == "kimai")
    }

    /// `isPasswordLogin()`.
    pub fn has_password_login(&self) -> bool {
        self.auth.as_deref() != Some("saml")
    }

    /// `getLocale()`: the locale of numbers and dates.
    pub fn locale(&self) -> &str {
        self.preference("locale").unwrap_or_else(|| self.language())
    }

    /// `getTimezone()`.
    pub fn timezone(&self) -> &str {
        self.preference("timezone")
            .unwrap_or(&self.request_timezone)
    }

    /// The time zone for the dates of a request. Kimai sets it before
    /// `UserPreferenceSubscriber` gives the user the default values, so the
    /// time zone of the system configuration has no effect on it.
    pub fn request_timezone(&self) -> &str {
        &self.request_timezone
    }

    /// `getFirstDayOfWeek()`.
    pub fn first_day_of_week(&self) -> &str {
        self.preference("first_weekday")
            .unwrap_or(DEFAULT_FIRST_WEEKDAY)
    }

    /// `isEnabled()`.
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// `getTotpSecret()`, if the login of the user needs a code: an empty text
    /// if there is no secret.
    pub fn totp_secret(&self) -> Option<&str> {
        self.totp_secret.as_deref()
    }

    /// `getPreferenceValue($name)`: `None` for a preference that is not set.
    pub fn preference(&self, name: &str) -> Option<&str> {
        let found = self.preferences.iter().find(|(known, _)| known == name)?;
        found.1.as_deref()
    }

    /// `isExportDecimal()`: the user wants numbers in place of the hours and
    /// the minutes in a file.
    pub fn exports_decimal(&self) -> bool {
        let value = self.preference("export_decimal");
        value.is_some_and(|value| !["", "0"].contains(&value))
    }

    /// `getWorkContractMode()`. A preference without a value is no kind of
    /// contract.
    pub fn contract_mode(&self) -> &str {
        let mut preferences = self.preferences.iter();
        let found = preferences.find(|(name, _)| name == entity::WORK_CONTRACT_TYPE);
        found.map_or(NONE, |(_, value)| value.as_deref().unwrap_or_default())
    }

    /// `getHolidaysPerYear()`: the vacation days of a year.
    pub fn holidays_per_year(&self) -> f64 {
        half_days(self.preference("holidays").unwrap_or_default())
    }

    /// `getPreferenceDate($name)`: midnight of a day in the time zone of the
    /// user.
    ///
    /// # Errors
    ///
    /// The time zone of the user does not exist.
    pub fn preference_date(&self, name: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
        let Some(day) = self.preference(name) else {
            return Ok(None);
        };
        midnight(day, self.timezone())
    }

    /// `getLanguage()`.
    pub fn language(&self) -> &str {
        self.preference("language").unwrap_or(locales::DEFAULT)
    }

    /// `getSkin()`.
    pub fn skin(&self) -> &str {
        self.preference("skin").unwrap_or("default")
    }

    /// `hasSeenWizard($wizard)`.
    pub fn has_seen_wizard(&self, wizard: &str) -> bool {
        self.preference("__wizards__")
            .is_some_and(|seen| seen.split(',').any(|name| name == wizard))
    }

    /// `requiresPasswordReset()`.
    pub fn requires_password_reset(&self) -> bool {
        self.is_enabled && self.is_internal() && self.preference(PASSWORD_RESET) == Some("1")
    }

    /// `getSignatureDate()`.
    pub fn signature_date(&self) -> String {
        date_of(&self.signature_date).map_or_default(|date| date.format("Y-m-d\\TH:i:sP"))
    }

    /// `LastLoginSubscriber`: saves the time of a login, but not more than
    /// one time in 15 minutes.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn update_last_login(&self, database: &RequestDatabase) -> Result<(), Thrown> {
        let now = DateTimeImmutable::now();
        if let Some(last_login) = self.last_login
            && now.get_timestamp() - last_login < LAST_LOGIN_INTERVAL
        {
            return Ok(());
        }
        let parameters = php_array![now.format("Y-m-d H:i:s").as_str(), self.id];
        let sql = "UPDATE kimai2_users SET last_login = ? WHERE id = ?";
        database.execute(sql, &parameters).map(drop)
    }
}

impl UserInterface for User {
    fn get_roles(&self) -> Vec<String> {
        let mut roles: Vec<String> = Vec::new();
        for role in self.roles.iter().map(String::as_str).chain([ROLE_USER]) {
            if !roles.iter().any(|known| known == role) {
                roles.push(role.to_owned());
            }
        }
        roles
    }

    fn get_user_identifier(&self) -> String {
        self.username.clone()
    }

    fn as_equatable(&self) -> Option<&dyn EquatableInterface> {
        Some(self)
    }

    fn as_password_authenticated(&self) -> Option<&dyn PasswordAuthenticatedUserInterface> {
        Some(self)
    }
}

impl PasswordAuthenticatedUserInterface for User {
    fn get_password(&self) -> Option<String> {
        Some(self.password())
    }
}

impl EquatableInterface for User {
    fn is_equal_to(&self, user: &dyn UserInterface) -> bool {
        let object: &dyn PhpObject = user;
        object.downcast_ref::<Self>().is_some_and(|user| {
            self.id == user.id
                && self.password() == user.password()
                && self.username == user.username
                && self.is_enabled == user.is_enabled
                && self.signature_date() == user.signature_date()
        })
    }
}

impl PhpObject for User {
    fn class(&self) -> &str {
        USER
    }

    /// The properties are private.
    fn properties(&self) -> PhpArray {
        PhpArray::default()
    }

    fn magic_serialize(&self) -> Option<PhpArray> {
        Some(php_array![
            "id" => self.id,
            "username" => self.username.as_str(),
            "enabled" => self.is_enabled,
            "email" => self.email.as_str(),
            "password" => self.password(),
            "signatureDate" => self.signature_date.clone(),
        ])
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            USER_INTERFACE,
            EQUATABLE_INTERFACE,
            PASSWORD_AUTHENTICATED_USER_INTERFACE,
        ]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(class))
    }

    fn methods(&self) -> Vec<String> {
        [
            "getId",
            "getUsername",
            "getUserIdentifier",
            "getEmail",
            "getPassword",
            "getRoles",
            "getSignatureDate",
            "getLanguage",
            "getSkin",
            "isEnabled",
            "getAlias",
            "getAvatar",
            "getColor",
            "getDisplayName",
            "getFirstDayOfWeek",
            "getInitials",
            "getLocale",
            "getName",
            "getPreferences",
            "getPreferenceValue",
            "hasRole",
            "isExportDecimal",
            "isFirstDayOfWeekSunday",
            "getTimezone",
            "getTitle",
            "isAdmin",
            "isSuperAdmin",
        ]
        .map(str::to_owned)
        .into()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let argument = || arguments.first().and_then(text).unwrap_or_default();
        let value = match name.to_ascii_lowercase().as_str() {
            "getpreferencevalue" => {
                let name = argument();
                if self.has_preference(&name) {
                    optional(self.preference(&name))
                } else {
                    arguments.get(1).cloned().unwrap_or_default()
                }
            }
            "hasrole" => Value::Bool(self.has_role(&argument().to_uppercase())),
            "isexportdecimal" => optional(self.preference("export_decimal"))
                .is_truthy()
                .into(),
            "isfirstdayofweeksunday" => Value::Bool(self.first_day_of_week() == "sunday"),
            "getid" => Value::Int(self.id),
            "getusername" | "getuseridentifier" => Value::from(self.username.as_str()),
            "getemail" => Value::from(self.email.as_str()),
            "getpassword" => Value::from(self.password()),
            "getroles" => Value::Array(PhpArray::list(
                self.get_roles().into_iter().map(Value::from),
            )),
            "getsignaturedate" => Value::from(self.signature_date()),
            "getlanguage" => Value::from(self.language()),
            "getskin" => Value::from(self.skin()),
            "isenabled" => Value::Bool(self.is_enabled),
            "getalias" => optional(self.alias.as_deref()),
            "getavatar" => optional(self.avatar.as_deref()),
            "getcolor" => optional(self.color.as_deref()),
            "getdisplayname" | "getname" => Value::from(self.display_name()),
            "getfirstdayofweek" => Value::from(self.first_day_of_week()),
            "getinitials" => return Some(initials(self.display_name()).map(Value::from)),
            "getlocale" => Value::from(self.locale()),
            "getpreferences" => self.preferences(),
            "gettimezone" => Value::from(self.timezone()),
            "gettitle" => optional(self.title.as_deref()),
            "isadmin" => Value::Bool(self.is_admin()),
            "issuperadmin" => Value::Bool(self.is_super_admin()),
            _ => return None,
        };
        Some(Ok(value))
    }
}
