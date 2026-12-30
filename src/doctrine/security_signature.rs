//! `src/Doctrine/UserSecuritySignatureSubscriber.php`: a change of the
//! password, the address or the two-factor login of a user ends the sessions
//! of this user.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::{Key, Object, Thrown, Value};
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::event::ManagerEventArgs;

use super::entity::{read, read_text, related, write};
use super::mapping::{USER, USER_PREFERENCE};
use crate::user::PASSWORD_RESET;

/// A change of one of these fields resets the signature.
const FIELDS: [&str; 4] = ["email", "password", "totpEnabled", "enabled"];

/// The listener for `onFlush`.
pub struct UserSecuritySignatureSubscriber;

impl EventListener for UserSecuritySignatureSubscriber {
    fn call(&self, _: &str, arguments: &dyn EventArgs) -> Result<(), ListenerError> {
        let arguments: &dyn Any = arguments;
        let Some(arguments) = arguments.downcast_ref::<ManagerEventArgs>() else {
            return Ok(());
        };
        let manager = arguments.get_object_manager();
        let unit = manager.get_unit_of_work();
        let mut users = Vec::new();
        for entity in unit.get_scheduled_entity_updates() {
            let changes = unit.get_entity_change_set(&entity);
            let is_changed = |field: &str| changes.contains_key(&Key::from(field));
            if entity.class() == USER {
                // A secret is important only when the two-factor login is on.
                let has_new_secret =
                    is_changed("totpSecret") && read(&entity, "totpEnabled")?.is_truthy();
                if has_new_secret || FIELDS.into_iter().any(is_changed) {
                    add(&mut users, entity);
                }
            } else if entity.class() == USER_PREFERENCE
                && let Some(Value::Array(change)) = changes.get(&Key::from("value"))
            {
                let is_reset = |index: i64| change.get(&index.into()).is_some_and(is_reset_value);
                if is_password_reset(&entity)? && is_reset(1) && !is_reset(0) {
                    users_of(&mut users, &entity)?;
                }
            }
        }
        // An administrator asks for a new password for the first time.
        let insertions = unit.get_scheduled_entity_insertions();
        for entity in &insertions {
            if entity.class() == USER_PREFERENCE
                && is_password_reset(entity)?
                && is_reset_value(&read(entity, "value")?)
            {
                users_of(&mut users, entity)?;
            }
        }
        // A new user has no sessions.
        users.retain(|user| !insertions.iter().any(|new| Arc::ptr_eq(new, user)));
        let class = manager.get_class_metadata(USER)?;
        for user in users {
            reset_security_signature(&user)?;
            unit.recompute_single_entity_change_set(&class, &user)?;
        }
        Ok(())
    }
}

/// Adds a user that is not in the list yet.
fn add(users: &mut Vec<Object>, user: Object) {
    if !users.iter().any(|known| Arc::ptr_eq(known, &user)) {
        users.push(user);
    }
}

/// Adds the owner of a preference.
fn users_of(users: &mut Vec<Object>, preference: &Object) -> Result<(), Thrown> {
    if let Some(user) = related(preference, "user")? {
        add(users, user);
    }
    Ok(())
}

fn is_password_reset(preference: &Object) -> Result<bool, Thrown> {
    Ok(read_text(preference, "name")? == PASSWORD_RESET)
}

/// `isPasswordResetValue($value)`.
fn is_reset_value(value: &Value) -> bool {
    !matches!(value, Value::Array(_) | Value::Object(_))
        && value.to_php_string().is_some_and(|text| *text == *b"1")
}

/// `resetSecuritySignature()`: the date is always later than the old one.
fn reset_security_signature(user: &Object) -> Result<(), Thrown> {
    let now = DateTimeImmutable::now().get_timestamp();
    let last = date_of(&read(user, "signatureDate")?).map_or(0, |date| date.get_timestamp());
    let text = format!("@{}", now.max(last + 1));
    let date = DateTimeImmutable::new(&text, None).map_err(|error| thrown(&error))?;
    write(user, "signatureDate", Value::new_object(date))
}
