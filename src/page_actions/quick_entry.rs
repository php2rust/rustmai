//! `src/EventSubscriber/Actions/QuickEntryLinksSubscriber.php`: the button
//! from the times of a week to the list with the records.

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context};
use crate::form::date_range::{DateRange, link_text};

pub(super) fn links(context: &Context<'_>, payload: &PhpArray) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let user = payload.get(&Key::from("user")).and_then(Value::as_object);
    let Some(id) = user.and_then(|user| user.call_method("getId", &[])) else {
        return Ok(actions);
    };
    if !context.can("view_other_timesheet")? {
        return Ok(actions);
    }
    let mut parameters = php_array!["users" => PhpArray::list([id?])];
    let range = payload.get(&Key::from("query")).and_then(DateRange::of);
    if let Some(DateRange {
        begin: Some(begin),
        end: Some(end),
    }) = range
    {
        parameters.insert("daterange", link_text(&begin, &end).into());
    }
    let filter = php_array![
        "icon" => "timesheet-team",
        "title" => "timesheet.filter",
        "url" => context.path("admin_timesheet", parameters)?,
    ];
    actions.add("filter", filter);
    Ok(actions)
}
