//! `src/Doctrine/SecurityNotificationSubscriber.php`: finds the changes of an
//! account that its user gets a mail about. The mails go out when the changes
//! are stored.

use std::any::Any;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::event::ManagerEventArgs;
use php2rs_doctrine_orm::events;
use php2rs_doctrine_orm::unit_of_work::UnitOfWork;

use super::entity::{related, text};
use super::mapping::{ACCESS_TOKEN, USER};
use crate::mail::notification::{Change, SecurityNotificationMailer};

/// The listener for `onFlush` and `postFlush`.
pub struct SecurityNotificationSubscriber {
    /// The mailer reads the database, which has this listener.
    mailer: Weak<SecurityNotificationMailer>,
    changes: Mutex<Vec<Change>>,
}

/// The old and the new value of a field, if it has a change.
fn change(changes: &PhpArray, field: &str) -> Option<(Value, Value)> {
    let Some(Value::Array(change)) = changes.get(&Key::from(field)) else {
        return None;
    };
    let value = |index: i64| change.get(&index.into()).cloned().unwrap_or_default();
    Some((value(0), value(1)))
}

/// The old text of a field that has another text now. Small and capital
/// letters make no difference.
fn previous_text(changes: &PhpArray, field: &str) -> Option<String> {
    let (previous, new) = change(changes, field)?;
    let (previous, new) = (text(&previous)?, text(&new)?);
    (!previous.is_empty() && previous.to_lowercase() != new.to_lowercase()).then_some(previous)
}

/// The changes of a flush, in the order in which the mails go out.
fn changes(unit: &UnitOfWork) -> Result<Vec<Change>, Thrown> {
    let (mut emails, mut usernames) = (Vec::new(), Vec::new());
    let (mut enabled, mut disabled) = (Vec::new(), Vec::new());
    for user in unit.get_scheduled_entity_updates() {
        if user.class() != USER {
            continue;
        }
        let changes = unit.get_entity_change_set(&user);
        if let Some(previous) = previous_text(&changes, "email") {
            emails.push(Change::Email(Object::clone(&user), previous));
        }
        if let Some(previous) = previous_text(&changes, "username") {
            usernames.push(Change::Username(Object::clone(&user), previous));
        }
        if let Some((previous, new)) = change(&changes, "totpEnabled") {
            match (previous.is_truthy(), new.is_truthy()) {
                (false, true) => enabled.push(Change::TotpEnabled(user)),
                (true, false) => disabled.push(Change::TotpDisabled(user)),
                _ => {}
            }
        }
    }
    let mut found = [emails, usernames, enabled, disabled].concat();
    // Neither a new user nor one that is deleted gets a mail about a token.
    for token in unit.get_scheduled_entity_insertions() {
        if is_token(&token, |user| unit.is_scheduled_for_insert(user))? {
            found.push(Change::TokenCreated(token));
        }
    }
    for token in unit.get_scheduled_entity_deletions() {
        if is_token(&token, |user| unit.is_scheduled_for_delete(user))? {
            found.push(Change::TokenDeleted(token));
        }
    }
    Ok(found)
}

/// The entity is a token of a user that `is_ignored` does not name.
fn is_token(entity: &Object, is_ignored: impl Fn(&Object) -> bool) -> Result<bool, Thrown> {
    if entity.class() != ACCESS_TOKEN {
        return Ok(false);
    }
    Ok(related(entity, "user")?.is_some_and(|user| !is_ignored(&user)))
}

impl SecurityNotificationSubscriber {
    /// The listener with the mailer of the same request.
    pub fn new(mailer: &Arc<SecurityNotificationMailer>) -> Self {
        Self {
            mailer: Arc::downgrade(mailer),
            changes: Mutex::default(),
        }
    }

    /// Replaces the changes that wait, and gives the old ones.
    fn replace(&self, changes: Vec<Change>) -> Vec<Change> {
        let mut known = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *known, changes)
    }
}

impl EventListener for SecurityNotificationSubscriber {
    fn call(&self, event: &str, arguments: &dyn EventArgs) -> Result<(), ListenerError> {
        if event == events::POST_FLUSH {
            let changes = self.replace(Vec::new());
            if let Some(mailer) = self.mailer.upgrade() {
                for change in &changes {
                    mailer.notify(change);
                }
            }
            return Ok(());
        }
        let arguments: &dyn Any = arguments;
        if let Some(arguments) = arguments.downcast_ref::<ManagerEventArgs>() {
            let manager = arguments.get_object_manager();
            self.replace(changes(manager.get_unit_of_work())?);
        }
        Ok(())
    }
}
