//! `rememberUndo()` and `reopen()` of `Controller/AbsenceController.php`: the
//! decisions that a user can take back for 15 minutes.

use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::exception::Result as SessionResult;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::exception::Throwable;

use crate::model::Absence;

const PREFIX: &str = "holiday.undo.";
const SECONDS: i64 = 900;

/// The absences after a decision, in the session of the user.
pub(crate) struct Undo<'a>(pub(crate) &'a RequestHandle);

/// The state of an absence after the decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) id: i64,
    status: String,
    approved_at: Option<String>,
}

impl State {
    /// The absence did not change after the decision of this user.
    pub(crate) fn is_that_of(&self, absence: &Absence, user: i64) -> bool {
        absence.status.name() == self.status
            && absence.approved_by == Some(user)
            && absence.approved_at == self.approved_at
    }
}

fn field(value: &Value, name: &str) -> Value {
    let value = value
        .as_array()
        .and_then(|value| value.get(&Key::from(name)));
    value.cloned().unwrap_or_default()
}

/// The decision can still be taken back.
fn is_open(entry: &Value) -> bool {
    to_int(&field(entry, "at")) >= DateTimeImmutable::now().get_timestamp() - SECONDS
}

impl Undo<'_> {
    fn with<T>(
        &self,
        action: impl FnOnce(&dyn SessionInterface) -> SessionResult<T>,
    ) -> Result<T, Throwable> {
        let session = self.0.with_mut(Request::get_session).map_err(throwable)?;
        action(&*session).map_err(throwable)
    }

    /// Stores the absences, and gives the name for the address.
    pub(crate) fn store(&self, absences: &[Absence], user: i64) -> Result<String, Throwable> {
        for (name, entry) in self.with(|session| session.all())?.iter() {
            let Some(name) = text(&name.clone().into()) else {
                continue;
            };
            if name.starts_with(PREFIX) && !is_open(entry) {
                self.with(|session| session.remove(&name))?;
            }
        }
        let states = absences.iter().filter_map(|absence| {
            let at = absence.approved_at.as_deref();
            let state = php_array![
                "status" => absence.status.name(),
                "approved_at" => at.map_or(Value::Null, Value::from),
            ];
            Some((Key::Int(absence.id?), state.into()))
        });
        let entry = php_array![
            "user" => user,
            "absences" => states.collect::<PhpArray>(),
            "at" => DateTimeImmutable::now().get_timestamp(),
        ];
        let name = bin2hex(&random_bytes(8).map_err(throwable)?);
        let name = String::from_utf8_lossy(&name).into_owned();
        self.with(|session| session.set(&format!("{PREFIX}{name}"), entry.into()))?;
        Ok(name)
    }

    /// The absences of a decision, which the user can take back only once.
    pub(crate) fn take(&self, name: &str, user: i64) -> Result<Option<Vec<State>>, Throwable> {
        let name = format!("{PREFIX}{name}");
        let entry = self.with(|session| session.get(&name, Value::Null))?;
        self.with(|session| session.remove(&name))?;
        if to_int(&field(&entry, "user")) != user || !is_open(&entry) {
            return Ok(None);
        }
        let states = field(&entry, "absences");
        let states = states.as_array().into_iter().flat_map(PhpArray::iter);
        let states = states.map(|(id, state)| State {
            id: to_int(&id.clone().into()),
            status: text(&field(state, "status")).unwrap_or_default(),
            approved_at: text(&field(state, "approved_at")),
        });
        Ok(Some(states.collect()))
    }
}
