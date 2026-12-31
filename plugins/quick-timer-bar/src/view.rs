//! `Service/TimerBarViewFactory.php`: the values for the template of the bar.

use inline_edit::choices::{Choices, by_customer, permits_global_activities, related_id};
use inline_edit::quick_creator::permissions;
use inline_edit::trim;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, read, read_text, related};
use kimai_rs::plugin::PageView;
use kimai_rs::repository::tag;
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use twig::Error;

use crate::entry::running;
use crate::times;

/// `DATE_ATOM`.
pub(crate) const ATOM: &str = "Y-m-d\\TH:i:sP";

/// The project and the activity that the user had for a text.
struct Suggestion {
    description: String,
    project: i64,
    activity: i64,
}

/// `DateTimeFactory::createByUser($user)->getTimezone()`.
pub(crate) fn zone_of(user: &User) -> Result<DateTimeZone, Thrown> {
    DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))
}

/// `describeEntry($entry, $user, $locale)`.
pub(crate) fn entry(record: &Timesheet, user: &User, locale: &str) -> Result<PhpArray, Thrown> {
    let zone = zone_of(user)?;
    let begin = record.begin()?.map(|begin| begin.set_timezone(&zone));
    let begin = |format: &str| begin.as_ref().map_or_default(|begin| begin.format(format));
    let tags = record.tags()?;
    let tags = tags.iter().map(id_of).collect::<Result<Vec<_>, _>>()?;
    let mode = match record.billable_mode()? {
        Some(mode @ (BillableMode::Yes | BillableMode::No)) => mode,
        _ => BillableMode::Automatic,
    };
    let id = |property| Ok::<_, Thrown>(related_id(record.object(), property)?.unwrap_or_default());
    Ok(php_array![
        "id" => record.id()?.unwrap_or_default(),
        "description" => record.description()?,
        "projectId" => id("project")?,
        "activityId" => id("activity")?,
        "begin" => begin(ATOM),
        "beginDate" => begin("Y-m-d"),
        "beginTime" => begin(times::format(locale).php),
        "tagIds" => PhpArray::list(tags.into_iter().flatten().map(Value::from)),
        "billableMode" => mode.name(),
    ])
}

/// `findSuggestions($user)`: the last texts of the user.
fn suggestions(database: &RequestDatabase, user: &User) -> Result<Vec<Suggestion>, Thrown> {
    let zone = zone_of(user)?;
    let since = DateTimeImmutable::new("-120 days", Some(&zone));
    let since = since.map_err(|error| thrown(&error))?;
    let sql = include_str!("suggestions.sql");
    let parameters = php_array![user.id(), since.format("Y-m-d H:i:s")];
    let rows = database.rows(sql, &parameters)?;
    let rows = rows.iter().map(|row| {
        let value = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
        let description = value("description").to_php_string().unwrap_or_default();
        Suggestion {
            description: trim(&description.to_string_lossy()).to_owned(),
            project: to_int(&value("project_id")),
            activity: to_int(&value("activity_id")),
        }
    });
    Ok(rows.collect())
}

/// The names of the entities by their ids.
fn names(entities: &[Object]) -> Result<Vec<(i64, String)>, Thrown> {
    let names = entities.iter().map(|entity| {
        Ok((
            id_of(entity)?.unwrap_or_default(),
            read_text(entity, "name")?,
        ))
    });
    names.collect()
}

/// `filterSuggestions()`: the newest one for each text, if the user can still
/// select its project and its activity.
fn usable(
    suggestions: Vec<Suggestion>,
    projects: &[Object],
    activities: &[Object],
) -> Result<Vec<(Suggestion, String)>, Thrown> {
    let (projects, activities) = (names(projects)?, names(activities)?);
    let mut usable: Vec<(Suggestion, String)> = Vec::new();
    for suggestion in suggestions {
        let project = projects.iter().find(|(id, _)| *id == suggestion.project);
        let is_known = |(known, _): &(Suggestion, _)| known.description == suggestion.description;
        if let Some((_, name)) = project
            && activities.iter().any(|(id, _)| *id == suggestion.activity)
            && !usable.iter().any(is_known)
        {
            usable.push((suggestion, name.clone()));
        }
    }
    Ok(usable)
}

fn is_billable(entity: &Object) -> Result<bool, Thrown> {
    Ok(read(entity, "billable")?.is_truthy())
}

/// The values of a project. Its records are billable, if the project and its
/// customer are.
pub(crate) fn project(project: &Object) -> Result<PhpArray, Thrown> {
    let customer = related(project, "customer")?;
    let customer = customer.as_ref().map(is_billable).transpose()?;
    Ok(php_array![
        "id" => id_of(project)?.unwrap_or_default(),
        "name" => read_text(project, "name")?,
        "globalActivities" => permits_global_activities(project)?,
        "billable" => is_billable(project)? && customer != Some(false),
    ])
}

/// The values of an activity.
pub(crate) fn activity(activity: &Object) -> Result<PhpArray, Thrown> {
    Ok(php_array![
        "id" => id_of(activity)?.unwrap_or_default(),
        "name" => read_text(activity, "name")?,
        "projectId" => related_id(activity, "project")?.unwrap_or_default(),
        "billable" => is_billable(activity)?,
    ])
}

/// A list of the values of all entities.
fn all(
    entities: &[Object],
    describe: impl Fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<PhpArray, Thrown> {
    let values = entities.iter().map(|entity| Ok(describe(entity)?.into()));
    let values = values.collect::<Result<Vec<Value>, Thrown>>()?;
    Ok(PhpArray::list(values))
}

/// `create($user, $locale)`.
pub(crate) fn bar(page: &PageView<'_>, user: &User) -> Result<PhpArray, Error> {
    let choices = Choices {
        database: page.database,
        viewer: page.permissions.viewer_of(user)?,
    };
    let is_granted = |permission: &str| (page.is_granted)(permission, &Value::Null);
    let manager = page.database.manager()?;
    let (projects, activities) = (choices.projects()?, choices.activities(&[])?);
    let suggestions = suggestions(page.database, user)?;
    let suggestions = usable(suggestions, &projects, &activities)?;
    let first = suggestions.first().map(|(suggestion, _)| suggestion);
    let default_project = first.map_or(0, |suggestion| suggestion.project);
    let default_activity = first.map_or(0, |suggestion| suggestion.activity);
    let suggestions = suggestions.iter().map(|(suggestion, project)| {
        Value::Array(php_array![
            "description" => suggestion.description.as_str(),
            "projectId" => suggestion.project,
            "activityId" => suggestion.activity,
            "projectName" => project.as_str(),
        ])
    });
    let running = running(manager, user)?.into_iter().next();
    let can = |permission: &str| match &running {
        Some(running) => (page.is_granted)(permission, &running.value()),
        None => Ok(false),
    };
    let values = match &running {
        Some(running) => entry(running, user, user.locale())?,
        None => PhpArray::new(),
    };
    let tags = tag::visible(manager, None)?;
    let tags = all(&tags, |tag| {
        Ok(php_array!["id" => id_of(tag)?.unwrap_or_default(), "name" => read_text(tag, "name")?])
    })?;
    let mode = TrackingMode::active(page.configuration)?;
    Ok(php_array![
        "running" => values,
        "canEditRunning" => can("edit")?,
        "canStopRunning" => can("stop")?,
        "customers" => by_customer(&projects, project)?,
        "activities" => all(&activities, activity)?,
        "suggestions" => PhpArray::list(suggestions),
        "tags" => tags,
        "canCreateTags" => is_granted("create_tag")?,
        "canEditBillable" => is_granted("edit_billable_own_timesheet")?,
        "canEnterTimes" => mode.can_edit_begin() && mode.can_edit_end(),
        "quickCreate" => permissions(&choices, is_granted)?,
        "defaultProjectId" => default_project,
        "defaultActivityId" => default_activity,
        "timeFormat" => times::format(user.locale()).script,
        "today" => times::today(&zone_of(user)?)?.format("Y-m-d"),
        "timezone" => user.timezone(),
    ])
}
