//! What the session keeps about the timer.

use std::sync::Arc;

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Value, php_array};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::exception::Throwable;

const FOCUS: &str = "pomodoro.focus";
const BREAK: &str = "pomodoro.break_id";
const ID: &str = "id";
const DEADLINE: &str = "deadline";

pub(crate) struct Timer(Arc<dyn SessionInterface>);

impl Timer {
    pub(crate) fn of(request: &RequestHandle) -> Result<Self, Throwable> {
        let session = request.with_mut(Request::get_session);
        session.map(Self).map_err(throwable)
    }

    fn get(&self, name: &str) -> Result<Value, Throwable> {
        self.0.get(name, Value::Null).map_err(throwable)
    }

    /// The record of the break.
    pub(crate) fn break_id(&self) -> Result<Option<i64>, Throwable> {
        let id = self.get(BREAK)?;
        Ok((!id.is_null()).then(|| to_int(&id)))
    }

    /// `completedFocusId()`: the record of the work whose time is over.
    pub(crate) fn completed_focus_id(&self) -> Result<Option<i64>, Throwable> {
        let focus = self.get(FOCUS)?;
        let number = |name: &str| {
            let focus = focus.as_array()?;
            focus.get(&Key::from(name)).map(to_int)
        };
        let now = DateTimeImmutable::now().get_timestamp();
        let is_over = number(DEADLINE).is_some_and(|deadline| now >= deadline);
        Ok(number(ID).filter(|_| is_over))
    }

    fn replace(&self, name: &str, value: Value, other: &str) -> Result<(), Throwable> {
        self.0.set(name, value).map_err(throwable)?;
        self.0.remove(other).map(drop).map_err(throwable)
    }

    pub(crate) fn start_break(&self, id: i64) -> Result<(), Throwable> {
        self.replace(BREAK, id.into(), FOCUS)
    }

    pub(crate) fn start_focus(&self, id: i64, deadline: i64) -> Result<(), Throwable> {
        let focus = php_array![ID => id, DEADLINE => deadline];
        self.replace(FOCUS, focus.into(), BREAK)
    }
}
