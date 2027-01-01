//! `Service/GraphBuilder.php`: reads the entities, their colors and the
//! records of the last days.

use std::collections::{HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};
use kimai_rs::color;
use kimai_rs::date_time_factory::in_utc;
use kimai_rs::doctrine::RequestDatabase;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key as Name, PhpArray, Thrown, Value, php_array};

use crate::LOCK_FIELD;
use crate::graph::{Graph, Key, Kind, Node};
use crate::oklab::Hex;

const CUSTOMERS: &str = "SELECT id, name, color, visible FROM kimai2_customers";
const PROJECTS: &str = "SELECT id, name, color, visible, customer_id FROM kimai2_projects";
const ACTIVITIES: &str = "SELECT id, name, color, visible, project_id FROM kimai2_activities";
const HOURS: &str = "SELECT t.project_id, p.customer_id, t.activity_id, SUM(t.duration) AS duration \
                     FROM kimai2_timesheet t INNER JOIN kimai2_projects p ON t.project_id = p.id \
                     WHERE t.start_time >= ? \
                     GROUP BY t.project_id, p.customer_id, t.activity_id";
const DAYS: &str = "SELECT user, project_id, activity_id, date_tz FROM kimai2_timesheet \
                    WHERE start_time >= ? GROUP BY user, project_id, activity_id, date_tz";

fn field<'a>(row: &'a PhpArray, name: &str) -> &'a Value {
    row.get(&Name::from(name)).unwrap_or(&Value::Null)
}

fn text(value: &Value) -> Option<String> {
    let text = value.to_php_string()?;
    (!value.is_null()).then(|| text.to_string_lossy().into_owned())
}

/// The id in a column; nothing for `NULL`.
fn id(row: &PhpArray, name: &str) -> Option<i64> {
    let value = field(row, name);
    (!value.is_null()).then(|| to_int(value))
}

/// `loadLocks($metaClass, $field)`.
fn locks(database: &RequestDatabase, kind: Kind) -> Result<HashSet<i64>, Thrown> {
    let sql = match kind {
        Kind::Customer => {
            "SELECT customer_id AS id FROM kimai2_customers_meta WHERE name = ? AND value = ?"
        }
        Kind::Project => {
            "SELECT project_id AS id FROM kimai2_projects_meta WHERE name = ? AND value = ?"
        }
        Kind::Activity => {
            "SELECT activity_id AS id FROM kimai2_activities_meta WHERE name = ? AND value = ?"
        }
    };
    let rows = database.rows(sql, &php_array![LOCK_FIELD, "1"])?;
    Ok(rows.iter().filter_map(|row| id(row, "id")).collect())
}

/// `loadHours($windowDays)`: the recorded time of each entity.
fn hours(database: &RequestDatabase, since: Value) -> Result<HashMap<Key, f64>, Thrown> {
    let mut hours = HashMap::new();
    for row in database.rows(HOURS, &php_array![since])? {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a sum of durations is far below 2^53 seconds"
        )]
        let time = to_int(field(&row, "duration")) as f64 / 3600.0;
        for (kind, column) in [
            (Kind::Customer, "customer_id"),
            (Kind::Project, "project_id"),
            (Kind::Activity, "activity_id"),
        ] {
            let key = Key::new(kind, to_int(field(&row, column)));
            *hours.entry(key).or_default() += time;
        }
    }
    Ok(hours)
}

/// `build($windowDays)`.
pub(crate) fn load(database: &RequestDatabase, days: i64) -> Result<Graph, Thrown> {
    let since = DateTimeImmutable::new(&format!("-{days} days"), None);
    let since = in_utc(&since.map_err(|error| thrown(&error))?)?;
    let hours = hours(database, since.clone())?;
    let mut graph = Graph::default();
    for (kind, sql, parent_kind) in [
        (Kind::Customer, CUSTOMERS, None),
        (
            Kind::Project,
            PROJECTS,
            Some((Kind::Customer, "customer_id")),
        ),
        (
            Kind::Activity,
            ACTIVITIES,
            Some((Kind::Project, "project_id")),
        ),
    ] {
        let rows = database.rows(sql, &PhpArray::new())?;
        let locks = locks(database, kind)?;
        for row in rows {
            let parent =
                parent_kind.and_then(|(kind, column)| Some(Key::new(kind, id(&row, column)?)));
            let above = parent.and_then(|parent| graph.get(parent));
            let id = to_int(field(&row, "id"));
            let name = text(field(&row, "name")).unwrap_or_default();
            let own = text(field(&row, "color")).and_then(|color| Hex::parse(&color));
            let key = Key::new(kind, id);
            graph.add(Node {
                key,
                own: own.filter(|color| *color != Hex::NONE),
                generated: Hex::parse(color::for_text(&name)).unwrap_or(Hex::NONE),
                name,
                parent,
                is_visible: field(&row, "visible").is_truthy()
                    && above.is_none_or(|above| above.is_visible),
                is_locked: locks.contains(&id),
                hours: hours.get(&key).copied().unwrap_or_default(),
            });
        }
    }
    add_weeks(&mut graph, database, since)?;
    Ok(graph)
}

/// `loadCooccurrence($graph, $windowDays)`: the entities that a user recorded
/// in the same week.
fn add_weeks(graph: &mut Graph, database: &RequestDatabase, since: Value) -> Result<(), Thrown> {
    let mut weeks: IndexMap<(i64, String), [IndexSet<Key>; 3]> = IndexMap::new();
    for row in database.rows(DAYS, &php_array![since])? {
        let Some(day) = text(field(&row, "date_tz")) else {
            continue;
        };
        let day = DateTimeImmutable::new(&day, None).map_err(|error| thrown(&error))?;
        let user = to_int(field(&row, "user"));
        let week = weeks.entry((user, day.format("o-W"))).or_default();
        let [projects, activities, customers] = week;
        let project = Key::new(Kind::Project, to_int(field(&row, "project_id")));
        projects.insert(project);
        activities.insert(Key::new(Kind::Activity, to_int(field(&row, "activity_id"))));
        customers.extend(graph.get(project).and_then(|project| project.parent));
    }
    for keys in weeks.values().flatten() {
        for (index, one) in keys.iter().enumerate() {
            for other in keys.iter().skip(index + 1) {
                graph.add_week(*one, *other);
            }
        }
    }
    Ok(())
}
