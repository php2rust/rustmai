//! `src/Entity/User.php` and `src/Entity/UserPreference.php`: the methods
//! that change a user. The getters are in [`crate::doctrine::getters`].

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::hash::{Output, hash, hash_equals};
use php2rs_compatibility_tools::value::vars::parse_str;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object;
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{Call, construct, method, register_method, void_method};
use php2rs_doctrine_orm::run_now::run_now;

use super::preference::merge;
use super::{
    PASSWORD_RESET, ROLE_USER, language_of, midnight, preference_of, remove_role, stored_roles,
    timezone_of,
};
use crate::doctrine::entity::{collection_items, items, read, read_text, text, write};
use crate::doctrine::mapping::{USER, USER_PREFERENCE};
use crate::doctrine::methods::{argument_error, entity, getter, setter};
use crate::team::{add_team, remove_team};
use crate::working_time::mode;

/// `User::AUTH_INTERNAL`.
pub const AUTH_INTERNAL: &str = "kimai";
/// `UserPreference::WORK_CONTRACT_TYPE`.
pub const WORK_CONTRACT_TYPE: &str = "work_contract_type";
/// `User::PREFERENCE_PASSWORD_RESET_LINK`.
const PASSWORD_RESET_LINK: &str = "__pw_reset_link__";

/// `getPreference($name)`: the preference of a user, stored or not.
///
/// # Errors
///
/// What the database reports.
pub fn preference(user: &Object, name: &str) -> Result<Option<Object>, Thrown> {
    let name = name.replace(['.', '-'], "_");
    let preferences = read(user, "preferences")?;
    for item in run_now(collection_object::get_values(&preferences))? {
        if let Value::Object(item) = item
            && read_text(&item, "name")? == name
        {
            return Ok(Some(item));
        }
    }
    Ok(None)
}

/// The preferences that `getVisiblePreferences()` leaves out: an answer has
/// them in other fields, or only the pages use them.
const HIDDEN: [&str; 9] = [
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

/// `getVisiblePreferences()`: the preferences for a client of the API.
///
/// # Errors
///
/// What the database reports.
pub fn visible_preferences(user: &Object) -> Result<Vec<Object>, Thrown> {
    let mut visible = Vec::new();
    for preference in items(user, "preferences")? {
        let name = read_text(&preference, "name")?;
        let is_internal = name.is_empty() || name.starts_with('_');
        let is_enabled = read(&preference, "enabled")?.is_truthy();
        if !is_internal && is_enabled && !HIDDEN.contains(&name.as_str()) {
            visible.push(preference);
        }
    }
    Ok(visible)
}

/// `addPreference(new UserPreference($name, $value))`.
///
/// # Errors
///
/// What the database reports.
pub fn add_preference(user: &Object, name: &str, value: Option<&str>) -> Result<(), Thrown> {
    let value = value.map_or(Value::Null, Value::from);
    let preference = construct(USER_PREFERENCE, &[Value::from(name), value])?;
    write(&preference, "user", Value::Object(user.clone()))?;
    let preferences = read(user, "preferences")?;
    collection_object::add(&preferences, Value::Object(preference))
}

/// `setPreferenceValue($name, $value)`.
///
/// # Errors
///
/// What the database reports.
pub fn set_preference(user: &Object, name: &str, value: Option<&str>) -> Result<(), Thrown> {
    match preference(user, name)? {
        Some(preference) => write(&preference, "value", value.map_or(Value::Null, Value::from)),
        None => add_preference(user, name, value),
    }
}

/// `setRequiresPasswordReset($require)`.
///
/// # Errors
///
/// What the database reports.
pub fn set_requires_password_reset(user: &Object, is_required: bool) -> Result<(), Thrown> {
    let value = if is_required { "1" } else { "0" };
    set_preference(user, PASSWORD_RESET, Some(value))?;
    // The link of an earlier reset is not valid now.
    if let Some(link) = preference(user, PASSWORD_RESET_LINK)? {
        write(&link, "value", Value::Null)?;
    }
    if is_required {
        return Ok(());
    }
    write(user, "passwordRequestedAt", Value::Null)
}

/// `isInternalUser()`: the password of the user is in the database.
///
/// # Errors
///
/// The entity has no such property.
pub fn is_internal(user: &Object) -> Result<bool, Thrown> {
    let auth = text(&read(user, "auth")?);
    Ok(auth.is_none_or(|auth| auth == AUTH_INTERNAL))
}

/// `getLoginLinkHash($loginLink)`: it identifies a login link.
fn login_link_hash(link: &str) -> Option<String> {
    let (_, query) = link.split_once('?')?;
    text(parse_str(query.as_bytes()).get(&Key::from("hash"))?)
}

/// `hash('sha256', $hash)`. The link itself is not stored, because one could
/// open it.
fn stored_link_hash(link_hash: &str) -> Result<String, Thrown> {
    let hash = hash(b"sha256", link_hash.as_bytes(), Output::Hex)?;
    Ok(hash.to_string_lossy().into_owned())
}

/// `markPasswordResetLink($loginLink)`: only this link asks for a new
/// password.
///
/// # Errors
///
/// The link has no hash, or what the database reports.
pub fn mark_password_reset_link(user: &Object, link: &str) -> Result<(), Thrown> {
    let Some(hash) = login_link_hash(link).filter(|hash| !hash.is_empty()) else {
        let message = "Could not find hash in login link";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    };
    let hash = stored_link_hash(&hash)?;
    set_preference(user, PASSWORD_RESET_LINK, Some(&hash))
}

/// `isPasswordResetLink($loginLinkHash)`.
///
/// # Errors
///
/// What the database reports.
pub fn is_password_reset_link(user: &Object, hash: &str) -> Result<bool, Thrown> {
    let stored = preference_of(user, PASSWORD_RESET_LINK)?.unwrap_or_default();
    let hash = stored_link_hash(hash)?;
    Ok(!stored.is_empty() && hash_equals(stored.as_bytes(), hash.as_bytes()))
}

/// `markPasswordRequested()`.
///
/// # Errors
///
/// The entity has no such property.
pub fn mark_password_requested(user: &Object) -> Result<(), Thrown> {
    let now = Value::new_object(DateTimeImmutable::now());
    write(user, "passwordRequestedAt", now)
}

/// `isPasswordRequestNonExpired($seconds)`: the last request is not older.
///
/// # Errors
///
/// The entity has no such property.
pub fn has_requested_password(user: &Object, seconds: i64) -> Result<bool, Thrown> {
    let date = date_of(&read(user, "passwordRequestedAt")?);
    let now = DateTimeImmutable::now().get_timestamp();
    Ok(date.is_some_and(|date| date.get_timestamp() + seconds > now))
}

/// `requiresPasswordReset()`.
fn requires_password_reset(user: &Object) -> Result<bool, Thrown> {
    if !is_internal(user)? || !read(user, "enabled")?.is_truthy() {
        return Ok(false);
    }
    Ok(preference_of(user, PASSWORD_RESET)?.as_deref() == Some("1"))
}

/// `addRole($role)`. The role of all users is not stored.
///
/// # Errors
///
/// The entity has no roles.
pub fn add_role(user: &Object, role: &str) -> Result<(), Thrown> {
    let role = role.to_ascii_uppercase();
    let mut roles = stored_roles(user)?;
    if role == ROLE_USER || roles.contains(&role) {
        return Ok(());
    }
    roles.push(role);
    let roles = roles.into_iter().map(Value::from);
    write(user, "roles", Value::Array(PhpArray::list(roles)))
}

/// `setRoles($roles)`.
///
/// # Errors
///
/// The entity has no roles.
pub fn set_roles(user: &Object, roles: &Value) -> Result<(), Thrown> {
    write(user, "roles", PhpArray::new().into())?;
    if let Value::Array(roles) = roles {
        for role in roles.values().filter_map(text) {
            add_role(user, &role)?;
        }
    }
    Ok(())
}

/// `User::__construct()`.
fn construct_user(user: &Object) -> Result<(), Thrown> {
    let now = DateTime::object(DateTimeImmutable::now());
    write(user, "registeredAt", now)?;
    for property in ["preferences", "memberships"] {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(user, property, Value::Object(empty))?;
    }
    Ok(())
}

/// Declares a setter that cuts a text after `length` characters
/// (`StringHelper::ensureMaxLength()`).
fn cutting_setter(name: &str, property: &'static str, length: usize) {
    let body = void_method(move |this, call| {
        let text = text(&call.argument(0));
        let text = text.map(|text| text.chars().take(length).collect::<String>());
        write(this, property, text.map_or(Value::Null, Value::from))
    });
    register_method(USER, name, body);
}

/// Declares a setter for a preference that has a default value.
fn preference_setter(name: &str, preference: &'static str, default: fn() -> String) {
    let body = void_method(move |this, call| {
        let value = text(&call.argument(0)).unwrap_or_else(default);
        set_preference(this, preference, Some(&value))
    });
    register_method(USER, name, body);
}

/// The argument as text.
fn text_argument(argument: &Value) -> String {
    text(argument).unwrap_or_default()
}

/// `getWorkStartingDay()`: midnight of the day in the time zone of the user.
///
/// # Errors
///
/// The time zone of the user does not exist.
pub fn work_starting_day(user: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(day) = preference_of(user, "work_start_day")? else {
        return Ok(None);
    };
    midnight(&day, &timezone_of(user)?)
}

/// `getWorkContractMode()`. A preference without a value is no kind of
/// contract.
///
/// # Errors
///
/// What the database reports.
pub fn contract_mode(user: &Object) -> Result<String, Thrown> {
    match preference(user, WORK_CONTRACT_TYPE)? {
        Some(stored) => read_text(&stored, "value"),
        None => Ok(mode::NONE.to_owned()),
    }
}

/// Declares the methods for the roles, the teams and the password.
fn register_access() {
    let add = void_method(|this, call| add_role(this, &text_argument(&call.argument(0))));
    register_method(USER, "addRole", add);
    let remove = void_method(|this, call| remove_role(this, &text_argument(&call.argument(0))));
    register_method(USER, "removeRole", remove);
    let set = void_method(|this, call| set_roles(this, &call.argument(0)));
    register_method(USER, "setRoles", set);
    let add = void_method(|this, call| add_team(this, &entity(call)?));
    register_method(USER, "addTeam", add);
    let remove = void_method(|this, call| remove_team(this, &entity(call)?));
    register_method(USER, "removeTeam", remove);
    let requires = method(|this, _| requires_password_reset(this).map(Value::Bool));
    register_method(USER, "requiresPasswordReset", requires);
    let set =
        void_method(|this, call| set_requires_password_reset(this, call.argument(0).is_truthy()));
    register_method(USER, "setRequiresPasswordReset", set);
}

/// `setUsername(string $username)`. The error has the place of the call, so
/// that a form can tell it from an error in the method.
fn set_username(user: &Object, call: Call<'_>) -> Result<(), Thrown> {
    let name = call.argument(0);
    if name.is_null() {
        return Err(argument_error(
            USER,
            "setUsername",
            "username",
            "string",
            "null",
        ));
    }
    write(user, "username", name)
}

/// Declares the methods, one time for the process.
pub fn register() {
    register_method(
        USER,
        "__construct",
        void_method(|this, _| construct_user(this)),
    );
    for (name, property) in [
        ("setEmail", "email"),
        ("setAvatar", "avatar"),
        ("setColor", "color"),
        ("setEnabled", "enabled"),
        ("setSystemAccount", "systemAccount"),
        ("setSupervisor", "supervisor"),
        ("setPlainPassword", "plainPassword"),
        ("setPlainApiToken", "plainApiToken"),
    ] {
        setter(USER, name, property);
    }
    for (name, property) in [
        ("getPassword", "password"),
        ("getPlainPassword", "plainPassword"),
        ("getPlainApiToken", "plainApiToken"),
        ("getSignatureDate", "signatureDate"),
        ("isTotpAuthenticationEnabled", "totpEnabled"),
        ("getAuth", "auth"),
    ] {
        getter(USER, name, property);
    }
    register_method(USER, "setUsername", void_method(set_username));
    register_method(USER, "setUserIdentifier", void_method(set_username));
    cutting_setter("setAlias", "alias", 60);
    cutting_setter("setTitle", "title", 50);
    cutting_setter("setAccountNumber", "accountNumber", 30);

    preference_setter("setLanguage", "language", super::default_language);
    preference_setter("setLocale", "locale", super::default_language);
    preference_setter("setTimezone", "timezone", super::default_timezone);
    // The language was there before the locale.
    let locale = method(|this, _| {
        let stored = preference_of(this, "locale")?;
        stored
            .map_or_else(|| language_of(this), Ok)
            .map(Value::from)
    });
    register_method(USER, "getLocale", locale);
    let stored = method(|this, call| {
        let stored = preference(this, &text_argument(&call.argument(0)))?;
        Ok(stored.map_or(Value::Null, Value::Object))
    });
    register_method(USER, "getPreference", stored);
    let value = method(|this, call| {
        let value = preference(this, &text_argument(&call.argument(0)))?;
        value.map_or(Ok(call.argument(1)), |value| read(&value, "value"))
    });
    register_method(USER, "getPreferenceValue", value);
    let contract = method(|this, _| contract_mode(this).map(Value::from));
    register_method(USER, "getWorkContractMode", contract);
    let merge = void_method(|this, call| merge(this, &collection_items(&call.argument(0))?));
    register_method(USER, "setPreferences", merge);
    getter(USER, "getPreferences", "preferences");
    register_access();

    let construct_preference = void_method(|this, call| {
        write(this, "name", call.argument(0))?;
        write(this, "value", call.argument(1))
    });
    register_method(USER_PREFERENCE, "__construct", construct_preference);
    super::preference::register();
}
