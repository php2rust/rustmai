//! `Service/UndoStore.php` and `Service/UndoEntry.php`: for 15 minutes, a user
//! can take back an action of the same session.

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::exception::Throwable;

use crate::billing::Action;
use crate::items::list;

const WINDOW_SECONDS: i64 = 900;
const PREFIX: &str = "abrechnung.undo.";

/// An action that the user can take back.
pub(crate) struct Entry {
    pub(crate) user: i64,
    pub(crate) action: Action,
    /// The records that it changed, with the time of the change.
    pub(crate) changed: Vec<(i64, Option<i64>)>,
}

impl Entry {
    /// `allows($userId, $ids)`: only the same user, and only its records.
    pub(crate) fn allows(&self, user: i64, ids: &[i64]) -> bool {
        let is_known = |id: &i64| self.changed.iter().any(|(changed, _)| changed == id);
        user == self.user && ids.iter().all(is_known)
    }
}

/// Does something with the session.
fn with_session<T>(
    request: &RequestHandle,
    action: impl FnOnce(&dyn SessionInterface) -> symfony_http_foundation::exception::Result<T>,
) -> Result<T, Throwable> {
    let session = request.with_mut(Request::get_session);
    action(&*session.map_err(throwable)?).map_err(throwable)
}

/// `purge()`: removes the actions that are too old.
fn purge(request: &RequestHandle) -> Result<(), Throwable> {
    let limit = DateTimeImmutable::now().get_timestamp() - WINDOW_SECONDS;
    with_session(request, |session| {
        for (name, value) in session.all()?.iter() {
            let Key::Str(name) = name else { continue };
            let name = name.to_string_lossy();
            let at = value
                .as_array()
                .and_then(|value| value.get(&Key::from("at")));
            if name.starts_with(PREFIX) && at.map_or(0, to_int) < limit {
                session.remove(&name)?;
            }
        }
        Ok(())
    })
}

/// `remember($entry)`: the name of the action, which nobody can guess.
pub(crate) fn remember(request: &RequestHandle, entry: &Entry) -> Result<String, Throwable> {
    purge(request)?;
    let bytes = random_bytes(16).map_err(throwable)?;
    let id = String::from_utf8_lossy(&bin2hex(&bytes)).into_owned();
    let ids: Vec<_> = entry.changed.iter().map(|(id, _)| *id).collect();
    let modified = entry.changed.iter();
    let modified = modified.map(|(id, time)| (*id, time.map_or(Value::Null, Value::from)));
    let data = php_array![
        "user" => entry.user,
        "action" => entry.action.name(),
        "ids" => list(&ids),
        "modified" => PhpArray::from_iter(modified),
        "at" => DateTimeImmutable::now().get_timestamp(),
    ];
    with_session(request, |session| {
        session.set(&format!("{PREFIX}{id}"), data.into())
    })?;
    Ok(id)
}

/// `find($id)`.
pub(crate) fn find(request: &RequestHandle, id: &str) -> Result<Option<Entry>, Throwable> {
    purge(request)?;
    let data = with_session(request, |session| {
        session.get(&format!("{PREFIX}{id}"), Value::Null)
    })?;
    let get = |name: &str| data.as_array().and_then(|data| data.get(&Key::from(name)));
    let Some(action) = get("action").and_then(Value::to_php_string) else {
        return Ok(None);
    };
    let Some(action) = Action::of(&action.to_string_lossy()) else {
        return Ok(None);
    };
    let modified = get("modified").and_then(Value::as_array);
    let changed = modified.into_iter().flat_map(PhpArray::iter);
    let changed = changed.filter_map(|(id, time)| {
        let Key::Int(id) = id else { return None };
        Some((*id, (!time.is_null()).then(|| to_int(time))))
    });
    Ok(Some(Entry {
        user: get("user").map_or(0, to_int),
        action,
        changed: changed.collect(),
    }))
}

/// `forget($id)`.
pub(crate) fn forget(request: &RequestHandle, id: &str) -> Result<(), Throwable> {
    with_session(request, |session| {
        session.remove(&format!("{PREFIX}{id}")).map(drop)
    })
}
