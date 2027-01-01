//! `prepareReport()` of `src/Controller/Reporting/AbstractUserReportController.php`:
//! the work of a user, by customer, project and activity.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use super::statistic::{Amounts, Statistic, Unit};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, related};
use crate::doctrine::mapping::{ACTIVITY, PROJECT};
use crate::repository::find_by_ids;
use crate::repository::statistic::{StatisticQuery, Work, by_work};

/// The values of a row of the table.
fn row(name: &str, entity: Value, amounts: Amounts) -> PhpArray {
    php_array![
        name => entity,
        "duration" => amounts.duration,
        "rate" => amounts.rate,
        "internalRate" => amounts.internal_rate,
    ]
}

/// The projects of a customer.
struct Customer {
    id: i64,
    entity: Object,
    projects: PhpArray,
    amounts: Amounts,
}

fn entity(entities: &[Object], wanted: i64) -> Result<Option<Object>, Thrown> {
    for entity in entities {
        if id(entity)? == wanted {
            return Ok(Some(entity.clone()));
        }
    }
    Ok(None)
}

/// The rows of a project and its activities, with the time of the project.
fn project_row(
    work: &Work,
    project: &Object,
    activities: &[Object],
    empty: &Statistic,
) -> Result<(PhpArray, Amounts), Thrown> {
    let (mut statistic, mut amounts) = (empty.clone(), Amounts::default());
    let mut rows = PhpArray::new();
    for (id, activity) in &work.activities {
        // The original adds the days one after the other.
        let mut sum = Amounts::default();
        for total in statistic.add(activity) {
            amounts.add(total);
            sum.add(total);
        }
        let found = entity(activities, *id)?.map_or(Value::Int(*id), Value::Object);
        let mut row = row("activity", found, sum);
        row.insert("data", activity.clone().into());
        rows.insert(Key::Int(*id), row.into());
    }
    let mut row = row("project", Value::Object(project.clone()), amounts);
    row.insert("activities", rows.into());
    row.insert("data", statistic.into());
    Ok((row, amounts))
}

/// The rows for the template, with the ids of the customers as their keys.
///
/// # Errors
///
/// What the database reports.
pub fn rows(database: &RequestDatabase, query: &StatisticQuery<'_>) -> Result<PhpArray, Thrown> {
    rows_in(database, query, query.unit)
}

/// The same with other dates for the projects than for the activities.
///
/// # Errors
///
/// What the database reports.
pub fn rows_in(
    database: &RequestDatabase,
    query: &StatisticQuery<'_>,
    column: Unit,
) -> Result<PhpArray, Thrown> {
    let manager = database.manager()?;
    let found = by_work(database, query)?;
    let user = query.users.first().map(|(_, user)| user.clone());
    let empty = Statistic::new(column, query.begin, query.end, user.unwrap_or_default())?;
    let ids: Vec<_> = found.iter().map(|work| work.project).collect();
    let customer = [("entity.customer", "customer")];
    let projects = find_by_ids(manager, PROJECT, &ids, &customer)?;
    let ids = found.iter().flat_map(|work| &work.activities);
    let ids: Vec<_> = ids.map(|(id, _)| *id).collect();
    let activities = find_by_ids(manager, ACTIVITY, &ids, &[])?;

    let mut customers: Vec<Customer> = Vec::new();
    for work in &found {
        let Some(project) = entity(&projects, work.project)? else {
            continue;
        };
        let Some(customer) = related(&project, "customer")? else {
            continue;
        };
        let (row, amounts) = project_row(work, &project, &activities, &empty)?;
        let customer_id = id(&customer)?;
        let index = customers.iter().position(|known| known.id == customer_id);
        let index = index.unwrap_or_else(|| {
            customers.push(Customer {
                id: customer_id,
                entity: customer,
                projects: PhpArray::new(),
                amounts: Amounts::default(),
            });
            customers.len() - 1
        });
        let customer = &mut customers[index];
        customer.projects.insert(Key::Int(work.project), row.into());
        customer.amounts.add(amounts);
    }
    let rows = customers.into_iter().map(|customer| {
        let entity = Value::Object(customer.entity);
        let mut row = row("customer", entity, customer.amounts);
        row.insert("projects", customer.projects.into());
        (Key::Int(customer.id), Value::from(row))
    });
    Ok(rows.collect())
}
