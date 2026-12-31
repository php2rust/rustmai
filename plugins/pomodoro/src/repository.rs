//! The queries of `FocusController.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::doctrine::mapping::ACTIVITY;
use kimai_rs::repository::choices;
use kimai_rs::repository::query::Viewer;
use kimai_rs::settings;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

/// The name of the settings in the file.
pub(crate) const PART: &str = "pomodoro";
const DESTINATION: &str = "break_destination";
const PROJECT: &str = "project_id";
const ACTIVITY_ID: &str = "activity_id";
/// The names of the activity, the project and the customer for a break when no
/// setting tells the ids.
const NAMES: [(&str, &str); 3] = [
    ("activity", "Break"),
    ("project", "Pomodoro"),
    ("customer", "Internal"),
];

/// `configure()`: the rules for the settings.
pub(crate) fn check(part: &Value) -> Result<(), String> {
    let Some(part) = part.as_array() else {
        return Ok(());
    };
    if let Some(name) = part.keys().find(|name| **name != Key::from(DESTINATION)) {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        return Err(format!("Unrecognized option \"{name}\"."));
    }
    let Some(destination) = part.get(&Key::from(DESTINATION)).and_then(Value::as_array) else {
        return Ok(());
    };
    for name in [PROJECT, ACTIVITY_ID] {
        let is_valid = matches!(destination.get(&Key::from(name)), Some(Value::Int(1..)));
        if !is_valid {
            return Err(format!("\"{DESTINATION}.{name}\" must be an id."));
        }
    }
    Ok(())
}

/// The ids of the project and the activity in the settings.
fn configured() -> Result<Option<(i64, i64)>, Thrown> {
    let settings = settings::current().map_err(|error| Thrown::new("LogicException", error, 0))?;
    let part = settings.parts.get(PART).and_then(Value::as_array);
    let destination = part.and_then(|part| part.get(&Key::from(DESTINATION))?.as_array());
    Ok(destination.and_then(|destination| {
        let number = |name: &str| destination.get(&Key::from(name)).map(to_int);
        Some((number(PROJECT)?, number(ACTIVITY_ID)?))
    }))
}

/// The entity with this id, if the query has it.
fn only(mut builder: QueryBuilder, column: &str, id: i64) -> Result<Option<Object>, Thrown> {
    builder
        .and_where(vec![format!("{column} = :selection").into()])?
        .set_parameter("selection", id, None);
    let query = builder.get_query()?;
    match run_now(query.get_one_or_null_result(Some(HYDRATE_OBJECT)))? {
        Value::Object(entity) => Ok(Some(entity)),
        _ => Ok(None),
    }
}

/// `availableProject($user, $id)`.
pub(crate) fn available_project(
    database: &RequestDatabase,
    viewer: &Viewer,
    id: i64,
) -> Result<Option<Object>, Thrown> {
    let now = DateTimeImmutable::now();
    let manager = database.manager()?;
    let projects = choices::projects(manager, viewer, &[], &[], Some(&now), None)?;
    only(projects, "p.id", id)
}

/// `availableActivity($user, $project, $id)`.
pub(crate) fn available_activity(
    database: &RequestDatabase,
    viewer: &Viewer,
    project: &Object,
    activity: i64,
) -> Result<Option<Object>, Thrown> {
    let activities = choices::activities_of(database, viewer, &[], &[id(project)?])?;
    only(activities, "a.id", activity)
}

/// The project and the activity of a break.
pub(crate) struct Destination {
    pub(crate) project: Object,
    pub(crate) activity: Object,
}

/// The ids of the one activity with the names for a break.
fn named(database: &RequestDatabase) -> Result<Option<(i64, i64)>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["activity".into()])?
        .from(ACTIVITY, "activity", None)?
        .join("activity.project", "project", None, None, None)?
        .join("project.customer", "customer", None, None, None)?;
    for (entity, name) in NAMES {
        builder
            .and_where(vec![format!("{entity}.name = :{entity}").into()])?
            .and_where(vec![format!("{entity}.visible = true").into()])?
            .set_parameter(entity, name, None);
    }
    builder.set_max_results(Some(2))?;
    let found = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    let found: Vec<_> = found
        .as_array()
        .into_iter()
        .flat_map(PhpArray::values)
        .collect();
    let [Value::Object(activity)] = found.as_slice() else {
        return Ok(None);
    };
    let project = related(activity, "project")?;
    project
        .map(|project| Ok((id(&project)?, id(activity)?)))
        .transpose()
}

/// `findBreakDestination($user)`.
pub(crate) fn break_destination(
    database: &RequestDatabase,
    viewer: &Viewer,
) -> Result<Option<Destination>, Thrown> {
    let ids = match configured()? {
        Some(ids) => Some(ids),
        None => named(database)?,
    };
    let Some((project, activity)) = ids else {
        return Ok(None);
    };
    let Some(project) = available_project(database, viewer, project)? else {
        return Ok(None);
    };
    let activity = available_activity(database, viewer, &project, activity)?;
    Ok(activity.map(|activity| Destination { project, activity }))
}
