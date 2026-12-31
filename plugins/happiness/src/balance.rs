//! `Service/RetainerBalanceService.php` and
//! `Repository/RetainerAdjustmentRepository.php`: the hours that the customer
//! of a project pays for each month, and those that are left. The plugin
//! stores no balance, so a changed record changes it at once.

use std::collections::BTreeMap;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, related, text};
use kimai_rs::own_field::{self, field};
use php2rs_compatibility_tools::value::ops::{compare, to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;

use crate::SPACES;
use crate::fields::{HOURS, RETAINER, START, TEXT};
use crate::month::{Balance, Month, balances};

/// `EXCLUDED_ACTIVITY`: the time for this activity does not count.
pub(crate) const EXCLUDED_ACTIVITY: &str = "Faktureras ej";

/// `filter_var($value, FILTER_VALIDATE_BOOLEAN)` for the value of a field.
fn is_on(value: &Value) -> bool {
    let value = text(value).unwrap_or_default();
    let value = value.trim_matches(SPACES);
    let words = ["1", "true", "on", "yes"];
    words.iter().any(|word| value.eq_ignore_ascii_case(word))
}

/// The value of an own field of a project.
fn value_of(project: &Object, name: &str) -> Result<Value, Thrown> {
    field(project, name)?.map_or(Ok(Value::Null), |field| own_field::value(&field))
}

/// The value without spaces around it.
fn text_of(project: &Object, name: &str) -> Result<String, Thrown> {
    let value = text(&value_of(project, name)?).unwrap_or_default();
    Ok(value.trim_matches(SPACES).to_owned())
}

/// The projects in which a box is checked.
pub(crate) fn marked(database: &RequestDatabase, name: &str) -> Result<Vec<Object>, Thrown> {
    let query = database
        .manager()?
        .create_query(include_str!("marked_projects.dql"));
    query.set_parameter("name", name, None);
    let fields = run_now(query.get_result(HYDRATE_OBJECT))?;
    let mut projects = Vec::new();
    for field in fields.as_array().into_iter().flat_map(PhpArray::values) {
        let Value::Object(field) = field else {
            continue;
        };
        if is_on(&read(field, "value")?)
            && let Some(project) = related(field, "project")?
        {
            projects.push(project);
        }
    }
    Ok(projects)
}

/// `findProjects()`: the projects with hours for each month, in the order of
/// the names of the customers and of the projects.
pub(crate) fn projects(database: &RequestDatabase) -> Result<Vec<Object>, Thrown> {
    let mut projects = Vec::new();
    for project in marked(database, RETAINER)? {
        let customer = related(&project, "customer")?;
        let customer = customer.map_or(Ok(Value::Null), |customer| read(&customer, "name"))?;
        projects.push((customer, read(&project, "name")?, project));
    }
    projects.sort_by(|(customer, name, _), (other_customer, other_name, _)| {
        compare(customer, other_customer).then_with(|| compare(name, other_name))
    });
    Ok(projects.into_iter().map(|(.., project)| project).collect())
}

/// `isRetainer($project)`.
pub(crate) fn is_retainer(project: &Object) -> Result<bool, Thrown> {
    value_of(project, RETAINER).map(|value| is_on(&value))
}

/// `getHoursPerMonth($project)`.
pub(crate) fn hours(project: &Object) -> Result<f64, Thrown> {
    value_of(project, HOURS).map(|hours| to_float(&hours))
}

/// `getText($project)`.
pub(crate) fn report_text(project: &Object) -> Result<String, Thrown> {
    text_of(project, TEXT)
}

/// `getStartMonth($project)`: there is no balance before this month.
pub(crate) fn start(project: &Object) -> Result<Option<Month>, Thrown> {
    text_of(project, START).map(|month| Month::read(&month))
}

/// `getLoggedSeconds($project, $start)`: the time of each month. The month
/// is that of the user of the record, not that of the time in UTC.
fn logged(
    database: &RequestDatabase,
    project: i64,
    start: Month,
) -> Result<BTreeMap<String, i64>, Thrown> {
    let parameters = php_array![
        "project" => project,
        "excluded" => EXCLUDED_ACTIVITY.to_lowercase(),
        "from" => start.first_day(),
    ];
    let rows = database.rows(include_str!("logged_time.sql"), &parameters)?;
    let months = rows.iter().map(|row| {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let month = text(&field("month")).unwrap_or_default();
        (month, to_int(&field("seconds")))
    });
    Ok(months.collect())
}

/// `findByProject($project)`: what a person wrote in place of the balance of
/// the month before.
fn replaced(database: &RequestDatabase, project: i64) -> Result<BTreeMap<String, f64>, Thrown> {
    let sql = "SELECT month, hours FROM kimai2_happiness_retainer_adjustments WHERE project_id = ?";
    let rows = database.rows(sql, &php_array![project])?;
    let months = rows.iter().map(|row| {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let month = text(&field("month")).unwrap_or_default();
        (month, to_float(&field("hours")))
    });
    Ok(months.collect())
}

/// `setAdjustment($project, $month, $hours)`: without hours, the balance of
/// the month before counts again. The PHP plugin reports a success for a
/// change of hours that are already there but does not store it, because its
/// entity needs an explicit `persist()`; here the change is stored.
pub(crate) fn replace(
    database: &RequestDatabase,
    project: &Object,
    month: Month,
    hours: Option<f64>,
) -> Result<(), Thrown> {
    let project = id(project)?;
    let Some(hours) = hours else {
        let sql = "DELETE FROM kimai2_happiness_retainer_adjustments \
                   WHERE project_id = ? AND month = ?";
        database.execute(sql, &php_array![project, month.text()])?;
        return Ok(());
    };
    let sql = if replaced(database, project)?.contains_key(&month.text()) {
        "UPDATE kimai2_happiness_retainer_adjustments SET hours = ? \
         WHERE project_id = ? AND month = ?"
    } else {
        "INSERT INTO kimai2_happiness_retainer_adjustments (hours, project_id, month) \
         VALUES (?, ?, ?)"
    };
    database.execute(sql, &php_array![hours, project, month.text()])?;
    Ok(())
}

/// `getMonths($project, $until)`: the balance of each month until this one.
pub(crate) fn months(
    database: &RequestDatabase,
    project: &Object,
    until: Month,
) -> Result<Vec<Balance>, Thrown> {
    let Some(start) = start(project)?.filter(|start| *start <= until) else {
        return Ok(Vec::new());
    };
    let id = id(project)?;
    let logged = logged(database, id, start)?;
    let replaced = replaced(database, id)?;
    Ok(balances(
        (start, until),
        hours(project)?,
        &logged,
        &replaced,
    ))
}

/// `findLoggedTimesheets($project, $month)`: the records that count in a
/// month.
pub(crate) fn records(
    database: &RequestDatabase,
    project: &Object,
    month: Month,
) -> Result<Vec<Object>, Thrown> {
    if start(project)?.is_none_or(|start| start > month) {
        return Ok(Vec::new());
    }
    let query = database
        .manager()?
        .create_query(include_str!("logged_records.dql"));
    query.set_parameter("project", id(project)?, None);
    query.set_parameter("excluded", EXCLUDED_ACTIVITY.to_lowercase(), None);
    query.set_parameter("from", month.first_day(), None);
    query.set_parameter("until", month.next().first_day(), None);
    Ok(objects(&run_now(query.get_result(HYDRATE_OBJECT))?))
}

/// The entities that a query gives.
pub(crate) fn objects(result: &Value) -> Vec<Object> {
    let values = result.as_array().into_iter().flat_map(PhpArray::values);
    values.filter_map(Value::as_object).cloned().collect()
}
