//! `Repository/SummaryRepository.php` and `Service/RestrictedDescriptions.php`:
//! the work of some users, one row for each day, activity and description.

use std::collections::BTreeSet;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, text};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT};
use kimai_rs::repository::query::Viewer;
use kimai_rs::repository::{choices, find_by_ids, objects};
use kimai_rs::security::teams::{check_activity, check_project};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};

use crate::period::{DAY, Days};

/// What `trim()` removes.
const BLANKS: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\u{b}'];

/// A customer, project, activity or user.
#[derive(Debug, Clone)]
pub(crate) struct Named {
    pub(crate) id: i64,
    pub(crate) name: String,
    /// The own color, or an empty text.
    pub(crate) color: String,
}

/// The work of a day or of a month.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    /// The day, or the first day with work in the month.
    pub(crate) day: String,
    pub(crate) project: Named,
    pub(crate) customer: Named,
    pub(crate) activity: Named,
    /// The name is the alias, if there is one.
    pub(crate) user: Named,
    pub(crate) description: String,
    /// The viewer cannot see the description.
    pub(crate) is_hidden: bool,
    pub(crate) duration: i64,
    pub(crate) billable_duration: i64,
    pub(crate) rate: f64,
}

fn field(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// `cleanString($value)`.
fn clean(row: &PhpArray, name: &str) -> String {
    let value = text(&field(row, name)).unwrap_or_default();
    value.trim_matches(BLANKS).to_owned()
}

fn named(row: &PhpArray, kind: &str) -> Named {
    Named {
        id: to_int(&field(row, &format!("{kind}_id"))),
        name: text(&field(row, &format!("{kind}_name"))).unwrap_or_default(),
        color: clean(row, &format!("{kind}_color")),
    }
}

impl Row {
    /// `normaliseRow($row)`.
    fn of(row: &PhpArray) -> Self {
        let mut user = named(row, "user");
        let alias = clean(row, "user_alias");
        if !alias.is_empty() {
            user.name = alias;
        }
        Self {
            day: text(&field(row, "day")).unwrap_or_default(),
            project: named(row, "project"),
            customer: named(row, "customer"),
            activity: named(row, "activity"),
            user,
            description: clean(row, "description"),
            is_hidden: false,
            duration: to_int(&field(row, "duration")),
            billable_duration: to_int(&field(row, "billable_duration")),
            rate: to_float(&field(row, "rate")),
        }
    }
}

/// `findVisibleUserIds($viewer, $includeDisabled)`.
pub(crate) fn visible_users(
    database: &RequestDatabase,
    viewer: &Viewer,
    includes_disabled: bool,
) -> Result<Vec<i64>, Thrown> {
    let manager = database.manager()?;
    let users = if includes_disabled {
        choices::all_users(manager, viewer)?
    } else {
        choices::users(manager, viewer)?
    };
    objects(&users)?.iter().map(id).collect()
}

/// A place for each id, and the ids.
fn list(ids: &[i64]) -> (String, impl Iterator<Item = Value>) {
    let places = vec!["?"; ids.len()].join(", ");
    (places, ids.iter().copied().map(Value::Int))
}

/// `findDateBounds($userIds)`: the first and the last day with work.
pub(crate) fn bounds(
    database: &RequestDatabase,
    users: &[i64],
) -> Result<Option<[DateTimeImmutable; 2]>, Thrown> {
    if users.is_empty() {
        return Ok(None);
    }
    let (places, users) = list(users);
    let sql = format!(
        "SELECT MIN(t.date_tz) AS first, MAX(t.date_tz) AS last FROM kimai2_timesheet t \
         WHERE t.end_time IS NOT NULL AND t.user IN ({places})"
    );
    let rows = database.rows(&sql, &PhpArray::list(users))?;
    let day = |name| {
        let day = rows.first().and_then(|row| text(&field(row, name)));
        let day = day.map(|day| DateTimeImmutable::new(&day, None));
        day.transpose().map_err(|error| thrown(&error))
    };
    Ok(day("first")?.zip(day("last")?).map(Into::into))
}

/// `findRows($begin, $end, $userIds, $perMonth)`: the finished records of some
/// users.
pub(crate) fn rows(
    database: &RequestDatabase,
    days: &Days,
    users: &[i64],
    is_per_month: bool,
) -> Result<Vec<Row>, Thrown> {
    if users.is_empty() {
        return Ok(Vec::new());
    }
    let (day, group) = if is_per_month {
        ("MIN(t.date_tz)", "YEAR(t.date_tz), MONTH(t.date_tz)")
    } else {
        ("t.date_tz", "t.date_tz")
    };
    let (places, users) = list(users);
    let sql = format!(
        "SELECT {day} AS day, \
         p.id AS project_id, p.name AS project_name, p.color AS project_color, \
         c.id AS customer_id, c.name AS customer_name, c.color AS customer_color, \
         a.id AS activity_id, a.name AS activity_name, a.color AS activity_color, \
         u.id AS user_id, u.username AS user_name, u.alias AS user_alias, u.color AS user_color, \
         t.description AS description, SUM(t.duration) AS duration, \
         SUM(CASE WHEN t.billable = 1 THEN t.duration ELSE 0 END) AS billable_duration, \
         SUM(t.rate) AS rate \
         FROM kimai2_timesheet t \
         INNER JOIN kimai2_projects p ON t.project_id = p.id \
         INNER JOIN kimai2_customers c ON p.customer_id = c.id \
         INNER JOIN kimai2_activities a ON t.activity_id = a.id \
         INNER JOIN kimai2_users u ON t.user = u.id \
         WHERE t.end_time IS NOT NULL AND t.date_tz BETWEEN ? AND ? AND u.id IN ({places}) \
         GROUP BY {group}, p.id, p.name, p.color, c.id, c.name, c.color, \
         a.id, a.name, a.color, u.id, u.username, u.alias, u.color, t.description"
    );
    let days = [&days.begin, &days.end].map(|day| day.format(DAY).into());
    let parameters = PhpArray::list(days.into_iter().chain(users));
    let rows = database.rows(&sql, &parameters)?;
    Ok(rows.iter().map(Row::of).collect())
}

/// The ids of the entities that a check permits.
fn permitted(
    entities: Vec<Object>,
    check: impl Fn(&Object) -> Result<bool, Thrown>,
) -> Result<BTreeSet<i64>, Thrown> {
    let mut ids = BTreeSet::new();
    for entity in entities {
        if check(&entity)? {
            ids.insert(id(&entity)?);
        }
    }
    Ok(ids)
}

/// `hide($rows, $viewer)`: hides the descriptions of other users in projects
/// and activities of teams to which the viewer does not belong.
pub(crate) fn hide_descriptions(
    database: &RequestDatabase,
    viewer: &Viewer,
    rows: &mut [Row],
) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let others: Vec<_> = rows.iter().filter(|row| row.user.id != viewer.id).collect();
    if others.is_empty() {
        return Ok(());
    }
    let manager = database.manager()?;
    let ids = |id: fn(&Row) -> i64| {
        let ids: BTreeSet<_> = others.iter().map(|row| id(row)).collect();
        Vec::from_iter(ids)
    };
    let projects = find_by_ids(manager, PROJECT, &ids(|row| row.project.id), &[])?;
    let projects = permitted(projects, |project| check_project(viewer, project))?;
    let activities = find_by_ids(manager, ACTIVITY, &ids(|row| row.activity.id), &[])?;
    let activities = permitted(activities, |activity| check_activity(viewer, activity))?;
    for row in rows {
        let is_permitted =
            projects.contains(&row.project.id) && activities.contains(&row.activity.id);
        if row.user.id != viewer.id && !is_permitted {
            row.description = String::new();
            row.is_hidden = true;
        }
    }
    Ok(())
}
