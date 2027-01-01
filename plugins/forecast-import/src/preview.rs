//! `Import/Preview.php`: the plan for each person, with what the import does.

use std::cmp::Ordering;

use indexmap::IndexMap;
use kimai_rs::doctrine::entity::read_text;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use planner::entity::midnight;

use crate::importer::{ImportResult, Status, number};
use crate::plan::{Plan, Planned};
use crate::reservation::Reservations;
use crate::target::Kind;

/// An assignment or a removed plan.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the values of the template, which do not depend on each other"
)]
struct Row {
    status: Status,
    label: String,
    days: [String; 2],
    hours: Option<f64>,
    is_time_off: bool,
    /// The assignment, if the plan is not one that the import removes.
    planned: Option<(bool, usize, Option<String>)>,
    is_reservation: bool,
}

struct Person {
    name: String,
    rows: Vec<Row>,
    hours: f64,
}

impl Row {
    fn value(&self) -> Result<Value, Thrown> {
        let [begin, end] = &self.days;
        let (is_tentative, parts, comment) = self.planned.clone().unwrap_or((false, 1, None));
        Ok(php_array![
            "status" => self.status.name(),
            "label" => self.label.as_str(),
            "begin" => Value::new_object(midnight(begin)?),
            "end" => Value::new_object(midnight(end)?),
            "hoursPerDay" => self.hours.map_or(Value::Null, Value::Float),
            "timeOff" => self.is_time_off,
            "tentative" => is_tentative,
            "reservation" => self.is_reservation,
            "parts" => number(parts),
            "comment" => comment.map_or(Value::Null, Value::from),
        ]
        .into())
    }
}

impl Person {
    fn count(&self, status: Status) -> usize {
        self.rows.iter().filter(|row| row.status == status).count()
    }

    fn has_changes(&self) -> bool {
        self.rows.iter().any(|row| row.status != Status::Unchanged)
    }

    fn value(&self) -> Result<Value, Thrown> {
        let counts = Status::ALL.map(|status| (status.name(), number(self.count(status))));
        let rows = self.rows.iter().map(Row::value);
        Ok(php_array![
            "name" => self.name.as_str(),
            "counts" => PhpArray::from_iter(counts),
            "hours" => self.hours,
            "rows" => PhpArray::list(rows.collect::<Result<Vec<_>, _>>()?),
        ]
        .into())
    }
}

/// The name of the reservation, or those of the customer and the project.
fn label(planned: &Planned, reservations: &Reservations<'_>) -> Result<String, Thrown> {
    let target = &planned.target;
    if target.kind == Kind::TimeOff {
        return Ok(String::new());
    }
    if let Some(reservation) = target.reservation {
        return reservations.name(reservation);
    }
    let name = |entity: &Object| read_text(entity, "name");
    let customer = target.customer.as_ref().map(name);
    let customer = customer.transpose()?.unwrap_or_default();
    Ok(match &target.project {
        Some(project) => format!("{customer} / {}", name(project)?),
        None => customer,
    })
}

/// `byPerson($plan, $result)`.
pub(crate) fn by_person(
    plan: &Plan,
    result: &ImportResult,
    reservations: &Reservations<'_>,
) -> Result<PhpArray, Thrown> {
    let mut people: IndexMap<i64, Person> = IndexMap::new();
    let mut add = |(id, name): (i64, &str), row: Row, hours: f64| {
        let person = people.entry(id).or_insert_with(|| Person {
            name: name.to_owned(),
            rows: Vec::new(),
            hours: 0.0,
        });
        person.rows.push(row);
        person.hours += hours;
    };
    for (id, planned) in &plan.assignments {
        let (Some([begin, _]), Some([_, end])) = (planned.parts.first(), planned.parts.last())
        else {
            continue;
        };
        let status = result.statuses.get(id).copied();
        let row = Row {
            status: status.unwrap_or(Status::Created),
            label: label(planned, reservations)?,
            days: [begin.clone(), end.clone()],
            hours: planned.hours,
            is_time_off: planned.is_time_off(),
            planned: Some((
                planned.is_tentative,
                planned.parts.len(),
                planned.comment.clone(),
            )),
            is_reservation: planned.target.reservation.is_some(),
        };
        let hours = planned.total_hours()?;
        add((planned.user_id, &planned.user_name), row, hours);
    }
    for removed in &result.removed {
        let row = Row {
            status: Status::Removed,
            label: removed.label.clone(),
            days: removed.days.clone(),
            hours: removed.hours,
            is_time_off: removed.is_time_off,
            planned: None,
            is_reservation: false,
        };
        let (id, name) = &removed.user;
        add((*id, name), row, 0.0);
    }
    let mut people: Vec<Person> = people.into_values().collect();
    for person in &mut people {
        let order = |row: &Row| (row.status, row.days[0].clone());
        person.rows.sort_by_cached_key(order);
    }
    people.sort_by(by_changes);
    let people = people.iter().map(Person::value);
    Ok(PhpArray::list(people.collect::<Result<Vec<_>, _>>()?))
}

/// First the people with changes, then by name.
fn by_changes(one: &Person, other: &Person) -> Ordering {
    let by_changes = other.has_changes().cmp(&one.has_changes());
    by_changes.then_with(|| compare(&one.name.as_str().into(), &other.name.as_str().into()))
}
