//! `src/User/ExternalUserSanitizer.php`, and the parts of
//! `src/Entity/User.php` for the users of LDAP and SAML.

use std::sync::Arc;

use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::{Call, find_method, invoke};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_security_core::Error;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::user_badge::{
    CLASS as USER_BADGE, UserBadge,
};
use symfony_validator::groups::Groups;
use symfony_validator::validator::ValidatorInterface as _;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use super::User;
use super::entity::{AUTH_INTERNAL, preference};
use super::service::UserService;
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{read, read_text, text, write};
use crate::doctrine::mapping::USER;
use crate::validator::SaveError;

/// `User::AUTH_LDAP`.
pub const AUTH_LDAP: &str = "ldap";
/// `User::AUTH_SAML`.
pub const AUTH_SAML: &str = "saml";
/// The number of random bytes in a password that nobody knows.
const PASSWORD_LENGTH: i64 = 25;
/// The characters of a wrong value that go to the log.
const MAX_VALUE_LENGTH: usize = 100;

/// `User::EXTERNAL_MAPPING_ALLOWLIST`: the setters that a value of another
/// system can use.
const ALLOWED_SETTERS: [&str; 12] = [
    "setemail",
    "setavatar",
    "setalias",
    "settitle",
    "setaccountnumber",
    "setenabled",
    "setlanguage",
    "setlocale",
    "settimezone",
    "setroles",
    "setusername",
    "setuseridentifier",
];

/// The other setters of the user in Kimai that no method of this program is
/// for. A setting with one of them is ignored, but an unknown name is an error.
const OTHER_SETTERS: [&str; 14] = [
    "setapitoken",
    "setauth",
    "setpassword",
    "setlastlogin",
    "setregisteredat",
    "setconfirmationtoken",
    "setpreferencevalue",
    "setsuperadmin",
    "settotpsecret",
    "setunusablepassword",
    "setworkstartingday",
    "setlastworkingday",
    "setholidaysperyear",
    "setworkcontractmode",
];

/// `method_exists($user, $setter)`.
pub fn has_setter(setter: &str) -> bool {
    let name = setter.to_ascii_lowercase();
    find_method(USER, setter).is_some() || OTHER_SETTERS.contains(&name.as_str())
}

/// Gives a value of another system to a setter of a user.
///
/// # Errors
///
/// There is no such setter, or it does not take the value.
pub fn map_attribute(user: &Object, setter: &str, value: &Value) -> Result<(), Thrown> {
    let name = setter.to_ascii_lowercase();
    if !has_setter(setter) {
        let message = format!("Unknown mapping method: {setter}");
        return Err(Thrown::new("Exception", message, 0));
    }
    if !ALLOWED_SETTERS.contains(&name.as_str()) {
        // Another system never gives a local password, for example.
        tracing::warn!("Ignoring forbidden attribute mapping: {setter}");
        return Ok(());
    }
    if matches!(value, Value::Array(_)) != (name == "setroles") {
        let message = format!("App\\Entity\\User::{setter}(): the argument has the wrong type");
        return Err(Thrown::new("TypeError", message, 0));
    }
    let value = match name.as_str() {
        "setenabled" => Value::Bool(value.is_truthy()),
        _ => value.clone(),
    };
    invoke(user, setter, Call::with(&[value])).map(drop)
}

/// `setAuth($auth)`. The local password is not valid after a change.
///
/// # Errors
///
/// The system has no random numbers.
pub fn set_auth(user: &Object, auth: &str) -> Result<(), Thrown> {
    let current = text(&read(user, "auth")?);
    if auth != current.as_deref().unwrap_or(AUTH_INTERNAL) {
        // `setUnusablePassword()`.
        let password = bin2hex(&random_bytes(PASSWORD_LENGTH)?);
        write(user, "password", Value::from(""))?;
        write(
            user,
            "plainPassword",
            Value::String(PhpString::from(password)),
        )?;
    }
    write(user, "auth", Value::from(auth))
}

/// `switchToInternalAuth()`.
///
/// # Errors
///
/// What the database reports.
pub fn switch_to_internal(user: &Object) -> Result<(), Thrown> {
    write(user, "auth", Value::from(AUTH_INTERNAL))?;
    write(user, "password", Value::from(""))?;
    match preference(user, "ldap_dn")? {
        Some(dn) => write(&dn, "value", Value::Null),
        None => Ok(()),
    }
}

/// `isValidField($user, $field, $value, $groups)`.
fn is_valid(
    validator: &RecursiveValidator,
    user: &Object,
    field: &str,
    groups: &[&str],
) -> Result<bool, Thrown> {
    let groups: Vec<_> = groups.iter().map(|&group| group.into()).collect();
    let groups = (!groups.is_empty()).then_some(Groups::List(groups));
    let violations = validator
        .validate_property(user, field, groups)
        .map_err(|error| error.to_thrown())?;
    if violations.is_empty() {
        return Ok(true);
    }
    let messages: Vec<_> = violations
        .iter()
        .map(|found| found.get_message().to_php_string())
        .collect();
    let mut value = read_text(user, field)?;
    if let Some((end, _)) = value.char_indices().nth(MAX_VALUE_LENGTH) {
        value.truncate(end);
        value.push_str("...");
    }
    tracing::warn!(
        "Ignoring invalid value \"{value}\" for the field \"{field}\" of user \"{}\", please check your attribute mapping: {messages:?}",
        read_text(user, "username")?,
    );
    Ok(false)
}

/// `sanitize($user)`: a wrong avatar does not stop a sign-in.
///
/// # Errors
///
/// A rule cannot be checked.
pub fn sanitize(validator: &RecursiveValidator, user: &Object) -> Result<(), Thrown> {
    if read(user, "avatar")?.is_null() || is_valid(validator, user, "avatar", &[])? {
        return Ok(());
    }
    write(user, "avatar", Value::Null)
}

/// `sanitizeEmail($user, $previousEmail)`: an address that this program would
/// refuse does not take the place of the one before.
///
/// # Errors
///
/// A rule cannot be checked.
pub fn sanitize_email(
    validator: &RecursiveValidator,
    user: &Object,
    previous: &str,
) -> Result<(), Thrown> {
    let email = text(&read(user, "email")?);
    if email.is_none_or(|email| email == previous)
        || is_valid(validator, user, "email", &["Default", "Profile"])?
    {
        return Ok(());
    }
    write(user, "email", Value::from(previous))
}

/// The stored entity of a user; none for a user that is not stored.
///
/// # Errors
///
/// What the database reports.
pub fn load(database: &RequestDatabase, user: &User) -> Result<Option<Object>, Thrown> {
    let repository = database.manager()?.get_repository(USER)?;
    run_now(repository.find_one_by(&php_array!["id" => user.id()], None))
}

/// `saveUser($user)` at the end of a sign-in: the user for the session.
///
/// # Errors
///
/// `AuthenticationException` for a user that breaks a rule or that the database
/// does not take.
pub fn store(
    service: &UserService,
    configuration: &SystemConfiguration,
    user: &Object,
    system: &str,
) -> Result<UserRef, Error> {
    if let Err(error) = service.save(user) {
        let reason = match error {
            SaveError::Invalid(violations) => {
                let violations = violations.iter().map(|violation| {
                    let path = violation.get_property_path();
                    format!(
                        "{path}: {}",
                        violation.get_message().to_php_string().to_string_lossy()
                    )
                });
                violations.collect::<Vec<_>>().join(", ")
            }
            SaveError::Other(thrown) => thrown.message.to_string_lossy().into_owned(),
        };
        let username = read_text(user, "username").map_err(Error::thrown)?;
        tracing::error!("Failed creating or updating {system} user \"{username}\": {reason}");
        let message = format!("Failed creating or updating user \"{username}\": {reason}");
        return Err(Error::new(Class::Authentication, message));
    }
    let user = User::from_entity(user).map_err(Error::thrown)?;
    Ok(Arc::new(user.with_default_preferences(configuration)))
}

/// Puts the stored user in the place of the one that a passport has. PHP
/// changes the object itself.
///
/// # Errors
///
/// The user has no name.
pub fn replace_user(passport: &mut Passport, user: UserRef) -> Result<(), Error> {
    let username = user.get_user_identifier();
    let badge = UserBadge::with_loader(&username, move |_, _| Ok(Some(user.clone())))?;
    let mut changed = Passport::default();
    changed.add_badge(Arc::new(badge), None);
    for (class, badge) in passport.get_badges() {
        if class != USER_BADGE {
            changed.add_badge(Arc::clone(badge), Some(class));
        }
    }
    for (name, value) in passport.get_attributes().iter() {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        changed.set_attribute(&name, value.clone());
    }
    *passport = changed;
    Ok(())
}
