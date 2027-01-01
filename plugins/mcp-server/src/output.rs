//! `Mcp/EntityFormatter.php`: the few values of an entity that an agent
//! needs, with names that do not change.

use kimai_rs::doctrine::entity::{read, related};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

/// `DateTimeInterface::ATOM`.
pub(crate) const ATOM: &str = "Y-m-d\\TH:i:sP";

/// A value of an entity that can be missing.
fn read_of(entity: Option<&Object>, property: &str) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| read(entity, property))
}

/// `customer($customer)`.
pub(crate) fn customer(customer: &Object) -> Result<PhpArray, Thrown> {
    Ok(php_array![
        "id" => read(customer, "id")?,
        "name" => read(customer, "name")?,
        "number" => read(customer, "number")?,
        "visible" => read(customer, "visible")?,
    ])
}

/// `project($project)`.
pub(crate) fn project(project: &Object) -> Result<PhpArray, Thrown> {
    let customer = related(project, "customer")?;
    Ok(php_array![
        "id" => read(project, "id")?,
        "name" => read(project, "name")?,
        "number" => read(project, "number")?,
        "visible" => read(project, "visible")?,
        "customer_id" => read_of(customer.as_ref(), "id")?,
        "customer_name" => read_of(customer.as_ref(), "name")?,
    ])
}

/// `activity($activity)`.
pub(crate) fn activity(activity: &Object) -> Result<PhpArray, Thrown> {
    let project = related(activity, "project")?;
    Ok(php_array![
        "id" => read(activity, "id")?,
        "name" => read(activity, "name")?,
        "number" => read(activity, "number")?,
        "visible" => read(activity, "visible")?,
        "global" => project.is_none(),
        "project_id" => read_of(project.as_ref(), "id")?,
        "project_name" => read_of(project.as_ref(), "name")?,
    ])
}

/// The minutes from the begin of a record to its end, or to now.
pub(crate) fn minutes(record: &Timesheet) -> Result<Option<i64>, Thrown> {
    let Some(begin) = record.begin()? else {
        return Ok(None);
    };
    let end = record.end()?.unwrap_or_else(DateTimeImmutable::now);
    let seconds = end.get_timestamp() - begin.get_timestamp();
    Ok(Some(seconds.div_euclid(60)))
}

/// `timesheet($timesheet)`.
pub(crate) fn timesheet(record: &Timesheet) -> Result<PhpArray, Thrown> {
    let (project, customer) = (record.project()?, record.customer()?);
    let activity = record.activity()?;
    let minutes = minutes(record)?.map_or(Value::Null, Value::from);
    let is_running = record.is_running()?;
    let time = |date: Option<DateTimeImmutable>| {
        date.map_or(Value::Null, |date| Value::from(date.format(ATOM)))
    };
    let tags = record.tag_names()?.into_iter().map(Value::from);
    Ok(php_array![
        "id" => read(record.object(), "id")?,
        "running" => is_running,
        "begin" => time(record.begin()?),
        "end" => time(record.end()?),
        "duration_minutes" => minutes.clone(),
        "elapsed_minutes" => if is_running { minutes } else { Value::Null },
        "description" => read(record.object(), "description")?,
        "tags" => PhpArray::list(tags),
        "project_id" => read_of(project.as_ref(), "id")?,
        "project_name" => read_of(project.as_ref(), "name")?,
        "customer_name" => read_of(customer.as_ref(), "name")?,
        "activity_id" => read_of(activity.as_ref(), "id")?,
        "activity_name" => read_of(activity.as_ref(), "name")?,
    ])
}
