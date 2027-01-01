//! `src/Calendar/*.php`: what the page with the calendar shows.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_kernel::exception::Throwable;

use crate::color;
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id_of, items, read, read_text, related, text};
use crate::plugin::plugins;
use crate::repository::query::Viewer;
use crate::repository::timesheet::{find_by_ids, recent_activity_ids};
use crate::services::Services;
use crate::twig::object::view_object;
use crate::user::User;

/// `CalendarSourceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceType {
    Google,
    Ical,
    Json,
    Timesheet,
}

impl SourceType {
    /// The name in the script.
    const fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Ical => "ical",
            Self::Json => "json",
            Self::Timesheet => "timesheet",
        }
    }
}

/// `CalendarSource`: another calendar whose entries the page shows.
#[derive(Debug, Clone)]
pub struct CalendarSource {
    pub kind: SourceType,
    pub id: String,
    /// The address, which goes into a script as it is. For a calendar of
    /// Google, this is its id.
    pub uri: String,
    /// The page of Kimai cannot show a calendar without a color.
    pub color: String,
    /// More options for the script.
    pub options: PhpArray,
}

impl CalendarSource {
    /// `new GoogleSource($id, $uri, $color)`.
    pub fn google(id: impl Into<String>, uri: impl Into<String>, color: impl Into<String>) -> Self {
        Self {
            kind: SourceType::Google,
            id: id.into(),
            uri: uri.into(),
            color: color.into(),
            options: PhpArray::new(),
        }
    }

    fn view(self) -> Value {
        view_object(
            "App\\Calendar\\CalendarSource",
            [
                ("getTypeName", self.kind.name().into()),
                ("getId", self.id.into()),
                ("getUri", self.uri.into()),
                ("getColor", self.color.into()),
                ("getOptions", self.options.into()),
            ],
        )
    }
}

/// `CalendarQuery::setView($view)`: the period that the calendar shows.
pub fn view(name: &str) -> &'static str {
    match name {
        "agendaDay" | "day" => "day",
        "agendaWeek" | "week" => "week",
        _ => "month",
    }
}

/// `getConfiguration()`: the settings for the script.
pub fn configuration(configuration: &SystemConfiguration, user: &User) -> PhpArray {
    let find = |name: &str| configuration.find(&format!("calendar.{name}"));
    let string = |name| find(name).to_php_string().unwrap_or_default();
    let is_on = |name| find(name).is_truthy();
    let mut values = php_array![
        "dayLimit" => to_int(&find("day_limit")),
        "showWeekNumbers" => is_on("week_numbers"),
        "showWeekends" => is_on("weekends"),
        "businessTimeBegin" => string("businessHours.begin"),
        "businessTimeEnd" => string("businessHours.end"),
        "slotDuration" => string("slot_duration"),
        "timeframeBegin" => string("visibleHours.begin"),
        "timeframeEnd" => string("visibleHours.end"),
        "dragDropAmount" => to_int(&find("dragdrop_amount")),
        "entryTitlePattern" => find("title_pattern"),
    ];
    for plugin in plugins() {
        plugin.change_calendar_configuration(user, &mut values);
    }
    values
}

/// `getGoogleSources($user)`: the key for the calendars of Google, and those of
/// the settings file and of the plugins.
pub fn google(configuration: &SystemConfiguration, user: &User) -> Value {
    let key = configuration.find("calendar.google.api_key");
    if key.is_null() {
        return Value::Null;
    }
    let found = configuration.find_array("calendar.google.sources");
    let stored = found.iter().map(|(name, calendar)| {
        let find = |name: &str| {
            let calendar = calendar.as_array();
            let value = calendar.and_then(|calendar| calendar.get(&Key::from(name)));
            value.and_then(text).unwrap_or_default()
        };
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        CalendarSource::google(name, find("id"), find("color"))
    });
    let added = plugins()
        .iter()
        .flat_map(|plugin| plugin.google_calendars(user));
    let sources = stored.chain(added).map(CalendarSource::view);
    php_array!["apiKey" => key, "sources" => PhpArray::list(sources)].into()
}

/// `getSources($user)`: the other calendars, which only plugins have.
///
/// # Errors
///
/// What a plugin reports.
pub fn sources(services: &Services, user: &User) -> Result<PhpArray, Throwable> {
    let mut sources = Vec::new();
    for plugin in plugins() {
        sources.extend(plugin.calendar_sources(services, user)?);
    }
    let sources = sources.into_iter().map(CalendarSource::view);
    Ok(PhpArray::list(sources))
}

/// `DragAndDropEntry`: something that the user can drag into the calendar.
#[derive(Debug, Clone)]
pub struct DragEntry {
    /// What the script sends to the API.
    pub data: PhpArray,
    pub title: String,
    pub color: String,
    /// The block of the template for the entry.
    pub block: Option<&'static str>,
    /// The entities for that block.
    pub activity: Option<Object>,
    pub project: Option<Object>,
}

impl From<DragEntry> for Value {
    fn from(entry: DragEntry) -> Self {
        let object = |entity: Option<Object>| entity.map_or(Self::Null, Self::Object);
        let entry = php_array![
            "data" => entry.data,
            "title" => entry.title,
            "color" => entry.color,
            "blockName" => entry.block.map_or(Self::Null, Self::from),
            "activity" => object(entry.activity),
            "project" => object(entry.project),
        ];
        entry.into()
    }
}

/// `DragAndDropSource`: a box with such entries.
#[derive(Debug, Clone)]
pub struct DragSource {
    /// A translation key.
    pub title: &'static str,
    pub domain: &'static str,
    /// The route that gets the data of the entry, with its parameters.
    pub route: &'static str,
    pub parameters: PhpArray,
    /// The texts that the script replaces in the address, with the names of
    /// the data for them.
    pub replacer: PhpArray,
    pub method: &'static str,
    pub entries: Vec<DragEntry>,
    /// The template with the blocks of the entries.
    pub template: Option<&'static str>,
}

impl From<DragSource> for Value {
    fn from(source: DragSource) -> Self {
        let source = php_array![
            "title" => source.title,
            "translationDomain" => source.domain,
            "route" => source.route,
            "routeParams" => source.parameters,
            "routeReplacer" => source.replacer,
            "method" => source.method,
            "entries" => PhpArray::list(source.entries.into_iter().map(Self::from)),
            "blockInclude" => source.template.map_or(Self::Null, Self::from),
        ];
        source.into()
    }
}

/// `TimesheetEntry`: an entry that the user can drag into the calendar, to
/// make a record with the same work.
fn entry(record: &Object, copies_details: bool) -> Result<DragEntry, Thrown> {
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
    Ok(DragEntry {
        data,
        title,
        color: color::of_record(record)?,
        block: Some("dd_timesheet"),
        activity,
        project,
    })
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
    user: &User,
    viewer: &Viewer,
) -> Result<PhpArray, Thrown> {
    let limit = to_int(&configuration.find("calendar.dragdrop_amount"));
    if limit < 1 {
        return Ok(PhpArray::new());
    }
    let copies_details = configuration.find("calendar.dragdrop_data").is_truthy();
    let ids = recent_activity_ids(database, user.id(), None, limit, viewer)?;
    let mut records = find_by_ids(database, viewer, &ids)?;
    for plugin in plugins() {
        plugin.change_recent_activities(user, &mut records)?;
    }
    let entries = records.iter().map(|record| entry(record, copies_details));
    let mut sources = vec![DragSource {
        title: "recent.activities",
        domain: "messages",
        route: "post_timesheet",
        parameters: php_array!["full" => "true"],
        replacer: PhpArray::new(),
        method: "POST",
        entries: entries.collect::<Result<_, _>>()?,
        template: Some("calendar/drag-drop.html.twig"),
    }];
    for plugin in plugins() {
        plugin.change_drag_sources(user, limit, &mut sources)?;
    }
    Ok(PhpArray::list(sources.into_iter().map(Value::from)))
}
