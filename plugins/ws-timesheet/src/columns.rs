//! `EventSubscriber/TimesheetColumnDefaultsSubscriber.php`: a user who never
//! selected the columns of the own records sees the descriptions too.

use kimai_rs::bookmark::{Kind, find, save};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_http_kernel::event::ControllerEvent;
use symfony_http_kernel::exception::Throwable;

/// The route and the table have the same name.
const TABLE: &str = "timesheet";
/// A selection has all visible columns, so the usual ones are here too. The
/// table ignores a column that it does not have.
const COLUMNS: [&str; 9] = [
    "starttime",
    "endtime",
    "break",
    "duration",
    "customer",
    "project",
    "activity",
    "description",
    "actions",
];

/// `onController($event)`.
pub(crate) fn on_controller(
    services: &Services,
    event: &mut ControllerEvent,
) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let request = event.get_request();
    let route = request.with(|request| request.attributes().get("_route", Value::Null));
    if route.to_php_string().is_none_or(|route| route != TABLE) {
        return Ok(());
    }
    let Some(user) = services.current_user()? else {
        return Ok(());
    };
    let store = || {
        let database = &services.database;
        if find(database, user.id(), Kind::Columns, TABLE)?.is_some() {
            return Ok(());
        }
        let columns = COLUMNS.map(|column| (column.to_owned(), true.into()));
        let columns = serde_json::Map::from_iter(columns);
        let content = serde_json::Value::Object(columns).to_string();
        save(database, user.id(), Kind::Columns, TABLE, &content)
    };
    store().map_err(throwable)
}
