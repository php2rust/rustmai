//! `Tools/ListCustomers.php`, `Tools/ListProjects.php`,
//! `Tools/ListActivities.php`, `Tools/ListTimesheets.php`,
//! `Tools/GetTimeSummary.php` and `Tools/TimesheetQueryFactory.php`.

use kimai_rs::date_time_factory::{end_of_day, start_of_day};
use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::repository::query::{
    ActivityQuery, CustomerQuery, ProjectQuery, TimesheetQuery, Visibility,
};
use kimai_rs::repository::timesheet::{query_builder, team_restrictions};
use kimai_rs::repository::{activity, customer, objects, project};
use kimai_rs::search_term::SearchTerm;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use super::{Context, number, text_of};
use crate::failure::Failure;
use crate::output::{self, ATOM, minutes};
use crate::resolver::search_term;
use crate::server::given;

const DEFAULT_LIMIT: i64 = 50;
const HIGHEST_LIMIT: i64 = 500;
/// The most records in a sum.
const MOST_IN_SUMMARY: usize = 5000;

fn limit(arguments: &PhpArray) -> usize {
    let limit = given(arguments, "limit").map_or(DEFAULT_LIMIT, to_int);
    usize::try_from(limit.clamp(1, HIGHEST_LIMIT)).unwrap_or(usize::MAX)
}

fn visibility(arguments: &PhpArray) -> Visibility {
    match given(arguments, "visible") {
        Some(Value::Bool(false)) => Visibility::Both,
        _ => Visibility::Visible,
    }
}

fn term(arguments: &PhpArray) -> Option<SearchTerm> {
    let term = text_of(arguments, "term").filter(|term| !term.is_empty())?;
    Some(search_term(&term))
}

/// The first entities under a name, and their number.
fn list(
    name: &str,
    entities: &[Object],
    arguments: &PhpArray,
    write: fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<PhpArray, Failure> {
    let entities = entities.iter().take(limit(arguments)).map(write);
    let entities = entities.collect::<Result<Vec<_>, _>>()?;
    let count = entities.len();
    Ok(php_array![
        name => PhpArray::list(entities.into_iter().map(Value::Array)),
        "count" => number(count),
    ])
}

/// `ListCustomers::execute($arguments)`.
pub(super) fn list_customers(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let mut query = CustomerQuery::new(context.viewer.clone());
    query.visibility = visibility(arguments);
    query.base.search_term = term(arguments);
    let customers = customer::find_all(context.manager()?, &query)?;
    list("customers", &customers, arguments, output::customer)
}

/// `ListProjects::execute($arguments)`.
pub(super) fn list_projects(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let mut query = ProjectQuery::new(context.viewer.clone());
    query.visibility = visibility(arguments);
    query.base.search_term = term(arguments);
    if let Some(needle) = given(arguments, "customer") {
        query.customers = vec![id(&context.customer(needle, Visibility::Visible)?)?];
    }
    let projects = project::find_all(context.manager()?, &query)?;
    list("projects", &projects, arguments, output::project)
}

/// `ListActivities::execute($arguments)`.
pub(super) fn list_activities(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let mut query = ActivityQuery::new(context.viewer.clone());
    query.visibility = visibility(arguments);
    query.base.search_term = term(arguments);
    if let Some(needle) = given(arguments, "project") {
        query.projects = vec![id(&context.project(needle, Visibility::Visible)?)?];
    }
    let activities = activity::find_all(context.manager()?, &query)?;
    list("activities", &activities, arguments, output::activity)
}

/// `parseDate($value, $field)`: a day in the time zone of the user, or a time
/// with its own time zone.
fn date(context: &Context<'_>, value: &str, field: &str) -> Result<DateTimeImmutable, Failure> {
    let zone = DateTimeZone::new(context.user.timezone()).ok();
    let parse = |format| DateTimeImmutable::create_from_format(format, value, zone.as_ref());
    parse("!Y-m-d").or_else(|_| parse(ATOM)).map_err(|_| {
        Failure::Refused(format!(
            "Could not understand the date \"{value}\" for \"{field}\". Use YYYY-MM-DD or a full \
             ISO-8601 timestamp."
        ))
    })
}

/// `TimesheetQueryFactory::build($arguments)`, and the records of the user
/// that it finds.
fn records(
    context: &Context<'_>,
    arguments: &PhpArray,
    limit: usize,
) -> Result<Vec<Timesheet>, Failure> {
    let mut query = TimesheetQuery::new(Some(context.viewer.clone()));
    query.user = Some(context.viewer.id);
    if let Some(from) = text_of(arguments, "from") {
        query.begin = Some(start_of_day(&date(context, &from, "from")?)?);
    }
    if let Some(to) = text_of(arguments, "to") {
        query.end = Some(end_of_day(&date(context, &to, "to")?)?);
    }
    if let Some(needle) = given(arguments, "customer") {
        query.customers = vec![id(&context.customer(needle, Visibility::Both)?)?];
    }
    let project = given(arguments, "project");
    let project = project.map(|needle| context.project(needle, Visibility::Both));
    let project = project.transpose()?;
    if let Some(project) = &project {
        query.projects = vec![id(project)?];
    }
    if let Some(needle) = given(arguments, "activity") {
        let activity = context.activity(needle, project.as_ref(), Visibility::Both)?;
        query.activities = vec![id(&activity)?];
    }

    let database = &context.services.database;
    let mut builder = query_builder(database.manager()?, &query, &team_restrictions(database)?)?;
    builder.set_max_results(i64::try_from(limit).ok())?;
    let records = objects(&builder)?;
    Ok(records.into_iter().map(Timesheet::from_object).collect())
}

/// `ListTimesheets::execute($arguments)`.
pub(super) fn list_timesheets(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let records = records(context, arguments, limit(arguments))?;
    let mut total = 0;
    for record in &records {
        total += minutes(record)?.unwrap_or_default();
    }
    let entries = records.iter().map(output::timesheet);
    let entries = entries.collect::<Result<Vec<_>, _>>()?;
    Ok(php_array![
        "timesheets" => PhpArray::list(entries.into_iter().map(Value::Array)),
        "count" => number(records.len()),
        "total_minutes" => total,
    ])
}

/// The time of one project, one activity or one day.
struct Group {
    key: String,
    minutes: i64,
    entries: i64,
}

/// The name of the group in which a record is.
fn group_of(record: &Timesheet, group_by: &str) -> Result<String, Thrown> {
    let entity = match group_by {
        "day" => {
            let begin = record.begin()?.map(|begin| begin.format("Y-m-d"));
            return Ok(begin.unwrap_or_default());
        }
        "activity" => record.activity()?,
        _ => record.project()?,
    };
    entity.map_or_else(
        || Ok("Unassigned".to_owned()),
        |entity| read_text(&entity, "name"),
    )
}

/// `GetTimeSummary::execute($arguments)`.
pub(super) fn get_time_summary(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let group_by = text_of(arguments, "group_by").unwrap_or_else(|| "project".to_owned());
    let records = records(context, arguments, MOST_IN_SUMMARY)?;
    let mut groups: Vec<Group> = Vec::new();
    for record in &records {
        let (key, minutes) = (group_of(record, &group_by)?, minutes(record)?);
        let minutes = minutes.unwrap_or_default();
        if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
            group.minutes += minutes;
            group.entries += 1;
        } else {
            groups.push(Group {
                key,
                minutes,
                entries: 1,
            });
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.minutes));
    let total: i64 = groups.iter().map(|group| group.minutes).sum();
    let groups = groups.into_iter().map(|group| {
        let group = php_array![
            "key" => group.key,
            "minutes" => group.minutes,
            "entries" => group.entries,
        ];
        Value::Array(group)
    });
    let mut summary = php_array![
        "group_by" => group_by,
        "from" => given(arguments, "from").cloned().unwrap_or_default(),
        "to" => given(arguments, "to").cloned().unwrap_or_default(),
        "groups" => PhpArray::list(groups),
        "total_minutes" => total,
        "count" => number(records.len()),
    ];
    if records.len() >= MOST_IN_SUMMARY {
        let message = format!(
            "Only the first {MOST_IN_SUMMARY} entries were summed. Narrow the date range for an \
             accurate total."
        );
        summary.insert(Key::from("truncated"), message.into());
    }
    Ok(summary)
}
