//! `src/Calendar/*.php`: what the page with the calendar shows.
//!
//! Kimai asks its plugins for more calendars and more entries to drag. The
//! functions of this module are the places for them.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::color;
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id_of, items, read, read_text, related, text};
use crate::repository::query::Viewer;
use crate::repository::timesheet::{find_by_ids, recent_activity_ids};

/// `CalendarQuery::setView($view)`: the period that the calendar shows.
pub fn view(name: &str) -> &'static str {
    match name {
        "agendaDay" | "day" => "day",
        "agendaWeek" | "week" => "week",
        _ => "month",
    }
}

/// `getConfiguration()`: the settings for the script.
pub fn configuration(configuration: &SystemConfiguration) -> PhpArray {
    let find = |name: &str| configuration.find(&format!("calendar.{name}"));
    let text = |name| find(name).to_php_string().unwrap_or_default();
    let is_on = |name| find(name).is_truthy();
    php_array![
        "dayLimit" => to_int(&find("day_limit")),
        "showWeekNumbers" => is_on("week_numbers"),
        "showWeekends" => is_on("weekends"),
        "businessTimeBegin" => text("businessHours.begin"),
        "businessTimeEnd" => text("businessHours.end"),
        "slotDuration" => text("slot_duration"),
        "timeframeBegin" => text("visibleHours.begin"),
        "timeframeEnd" => text("visibleHours.end"),
        "dragDropAmount" => to_int(&find("dragdrop_amount")),
        "entryTitlePattern" => find("title_pattern"),
    ]
}

/// `getGoogleSources($user)`: the key for the calendars of Google. The
/// configuration of the port has no list of such calendars.
pub fn google(configuration: &SystemConfiguration) -> Value {
    let key = configuration.find("calendar.google.api_key");
    if key.is_null() {
        return Value::Null;
    }
    php_array!["apiKey" => key, "sources" => PhpArray::new()].into()
}

/// `getTimesheetColor($timesheet)`: the color of the activity, or that of the
/// project, or that of the customer.
fn color_of(record: &Object) -> Result<String, Thrown> {
    let project = related(record, "project")?;
    let customer = project.as_ref().map(|project| related(project, "customer"));
    let entities = [
        related(record, "activity")?,
        project,
        customer.transpose()?.flatten(),
    ];
    for entity in entities.iter().flatten() {
        let color = text(&read(entity, "color")?);
        if let Some(color) = color.filter(|color| color != color::DEFAULT) {
            return Ok(color);
        }
    }
    Ok(color::DEFAULT.to_owned())
}

/// `TimesheetEntry`: an entry that the user can drag into the calendar, to
/// make a record with the same work.
fn entry(record: &Object, copies_details: bool) -> Result<Value, Thrown> {
    let (activity, project) = (related(record, "activity")?, related(record, "project")?);
    let id = |entity: &Option<Object>| {
        let id = entity.as_ref().map(id_of).transpose()?.flatten();
        Ok::<_, Thrown>(id.map_or(Value::Null, Value::Int))
    };
    let mut data = php_array!["activity" => id(&activity)?, "project" => id(&project)?];
    if copies_details {
        let tags = items(record, "tags")?;
        let tags: Vec<_> = tags
            .iter()
            .map(|tag| read_text(tag, "name"))
            .collect::<Result<_, _>>()?;
        let tags = if tags.is_empty() {
            Value::Null
        } else {
            tags.join(",").into()
        };
        data.insert("description", read(record, "description")?);
        data.insert("tags", tags);
    }
    let title = match activity.as_ref().or(project.as_ref()) {
        Some(entity) => read_text(entity, "name")?,
        None => read_text(record, "description")?,
    };
    let value = |entity: Option<Object>| entity.map_or(Value::Null, Value::Object);
    let entry = php_array![
        "data" => data,
        "title" => title,
        "color" => color_of(record)?,
        "blockName" => "dd_timesheet",
        "activity" => value(activity),
        "project" => value(project),
    ];
    Ok(entry.into())
}

/// `getDragAndDropResources($user, $viewer)`: the lists with entries that the
/// user can drag into the calendar.
///
/// # Errors
///
/// What the database reports.
pub fn drag_and_drop(
    database: &RequestDatabase,
    configuration: &SystemConfiguration,
    user_id: i64,
    viewer: &Viewer,
) -> Result<PhpArray, Thrown> {
    let limit = to_int(&configuration.find("calendar.dragdrop_amount"));
    if limit < 1 {
        return Ok(PhpArray::new());
    }
    let copies_details = configuration.find("calendar.dragdrop_data").is_truthy();
    let ids = recent_activity_ids(database, user_id, None, limit, viewer)?;
    let records = find_by_ids(database, viewer, &ids)?;
    let entries = records.iter().map(|record| entry(record, copies_details));
    let recent = php_array![
        "title" => "recent.activities",
        "translationDomain" => "messages",
        "route" => "post_timesheet",
        "routeParams" => php_array!["full" => "true"],
        "routeReplacer" => PhpArray::new(),
        "method" => "POST",
        "entries" => PhpArray::list(entries.collect::<Result<Vec<_>, _>>()?),
        "blockInclude" => "calendar/drag-drop.html.twig",
    ];
    Ok(PhpArray::list([recent.into()]))
}
