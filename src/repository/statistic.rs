//! `src/Timesheet/TimesheetStatisticService.php`: the sums of the records of
//! some users for each day or month.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::list;
use super::query::Viewer;
use super::timesheet::add_permission_criteria_for_user;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::TIMESHEET;
use crate::plugin::plugins;
use crate::reporting::statistic::{Amounts, Statistic, StatisticDate, Unit};

/// `TimesheetStatisticQuery`.
pub struct StatisticQuery<'a> {
    pub unit: Unit,
    pub begin: &'a DateTimeImmutable,
    pub end: &'a DateTimeImmutable,
    /// The users with their ids.
    pub users: &'a [(i64, Value)],
    pub project: Option<i64>,
    /// The user who looks at the statistic.
    pub viewer: &'a Viewer,
}

impl StatisticQuery<'_> {
    fn empty(&self, user: &Value) -> Result<Statistic, Thrown> {
        Statistic::new(self.unit, self.begin, self.end, user.clone())
    }
}

/// The columns with the sums of the records that do not run.
fn query(
    database: &RequestDatabase,
    query: &StatisticQuery<'_>,
    columns: &[(&str, &str)],
) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    let users: Vec<_> = query.users.iter().map(|(id, _)| *id).collect();
    builder
        .select(vec!["COALESCE(SUM(t.rate), 0) as rate".into()])?
        .add_select(vec!["COALESCE(SUM(t.duration), 0) as duration".into()])?
        .add_select(vec![
            "COALESCE(SUM(t.internalRate), 0) as internalRate".into(),
        ])?
        .add_select(vec!["t.billable as billable".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![expr.between("t.date", ":begin", ":end")?.into()])?
        .and_where(vec![expr.r#in("t.user", ":user")?.into()])?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .set_parameter("begin", query.begin.format("Y-m-d"), None)
        .set_parameter("end", query.end.format("Y-m-d"), None)
        .set_parameter("user", list(&users), None);
    for (name, column) in columns {
        builder
            .add_select(vec![format!("{column} as {name}").into()])?
            .add_group_by(&[name])?;
    }
    builder.add_group_by(&["billable"])?;
    if let Some(project) = query.project {
        builder
            .and_where(vec![expr.eq("t.project", ":project").into()])?
            .set_parameter("project", project, None);
    }
    add_permission_criteria_for_user(database, &mut builder, query.viewer)?;
    for plugin in plugins() {
        plugin.change_statistics_query(&mut builder)?;
    }
    Ok(builder)
}

/// A row of the result of a query.
pub struct Row(PhpArray);

impl Row {
    /// The rows that a query finds.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn all(builder: &QueryBuilder) -> Result<Vec<Self>, Thrown> {
        let rows = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
        let Value::Array(rows) = rows else {
            return Ok(Vec::new());
        };
        let rows = rows.values().filter_map(Value::as_array);
        Ok(rows.cloned().map(Self).collect())
    }

    /// The value of a column.
    pub fn field(&self, name: &str) -> Value {
        self.0.get(&Key::from(name)).cloned().unwrap_or_default()
    }

    /// The value of a column as a text.
    pub fn text(&self, name: &str) -> String {
        text(&self.field(name)).unwrap_or_default()
    }

    /// The value of a column as an integer.
    pub fn number(&self, name: &str) -> i64 {
        to_int(&self.field(name))
    }

    /// The key of the day or the month.
    fn key(&self, unit: Unit) -> String {
        let (year, month) = (self.number("year"), self.number("month"));
        match unit {
            Unit::Day => format!("{year}-{month:02}-{:02}", self.number("day")),
            Unit::Month => format!("{year}-{month:02}"),
        }
    }

    /// The sums of the records.
    pub(super) fn amounts(&self) -> Amounts {
        Amounts {
            duration: self.number("duration"),
            rate: to_float(&self.field("rate")),
            internal_rate: to_float(&self.field("internalRate")),
        }
    }

    fn add_to(&self, date: &mut StatisticDate) {
        let amounts = self.amounts();
        date.total.add(amounts);
        if self.field("billable").is_truthy() {
            date.billable = amounts;
        }
    }
}

const YEAR: (&str, &str) = ("year", "YEAR(t.date)");
const MONTH: (&str, &str) = ("month", "MONTH(t.date)");
const DAY: (&str, &str) = ("day", "DAY(t.date)");
const USER: (&str, &str) = ("user", "IDENTITY(t.user)");
const PROJECT: (&str, &str) = ("project", "IDENTITY(t.project)");
const ACTIVITY: (&str, &str) = ("activity", "IDENTITY(t.activity)");

/// `getDailyStatistics($query)` and `getMonthlyStats($query)`: a statistic for
/// each user.
///
/// # Errors
///
/// What the database reports.
pub fn by_user(
    database: &RequestDatabase,
    statistic: &StatisticQuery<'_>,
) -> Result<Vec<Statistic>, Thrown> {
    let mut statistics = Vec::new();
    for (id, user) in statistic.users {
        statistics.push((*id, statistic.empty(user)?));
    }
    let columns: &[_] = match statistic.unit {
        Unit::Day => &[YEAR, MONTH, DAY, USER],
        Unit::Month => &[YEAR, MONTH, USER],
    };
    for row in Row::all(&query(database, statistic, columns)?)? {
        let user = row.number("user");
        let mut found = statistics.iter_mut().filter(|(id, _)| *id == user);
        let date = found.next().map(|(_, found)| found);
        if let Some(date) = date.and_then(|found| found.at(&row.key(statistic.unit))) {
            row.add_to(date);
        }
    }
    Ok(statistics.into_iter().map(|(_, found)| found).collect())
}

/// The statistic of the work in one activity of a project.
pub struct Work {
    pub project: i64,
    pub activities: Vec<(i64, Statistic)>,
}

/// `getDailyStatisticsGrouped($query)` and `getMonthlyStatisticsGrouped($query)`
/// for one user: the projects and the activities, in the order of the records.
///
/// # Errors
///
/// What the database reports.
pub fn by_work(
    database: &RequestDatabase,
    statistic: &StatisticQuery<'_>,
) -> Result<Vec<Work>, Thrown> {
    let users = by_user_and_work(database, statistic)?;
    Ok(users.into_iter().next().unwrap_or_default())
}

/// The same for each user of the query.
///
/// # Errors
///
/// What the database reports.
pub fn by_user_and_work(
    database: &RequestDatabase,
    statistic: &StatisticQuery<'_>,
) -> Result<Vec<Vec<Work>>, Thrown> {
    if statistic.users.is_empty() {
        return Ok(Vec::new());
    }
    let date: &[_] = match statistic.unit {
        Unit::Day => &[("date", "DATE(t.date)")],
        Unit::Month => &[YEAR, MONTH],
    };
    let columns: Vec<_> = date
        .iter()
        .chain(&[PROJECT, ACTIVITY, USER])
        .copied()
        .collect();
    let mut users: Vec<Vec<Work>> = statistic.users.iter().map(|_| Vec::new()).collect();
    for row in Row::all(&query(database, statistic, &columns)?)? {
        let user = row.number("user");
        let position = statistic.users.iter().position(|(id, _)| *id == user);
        let Some((found, (_, user))) =
            position.and_then(|index| users.get_mut(index).zip(statistic.users.get(index)))
        else {
            continue;
        };
        let (project, activity) = (row.number("project"), row.number("activity"));
        let index = found.iter().position(|work| work.project == project);
        let index = index.unwrap_or_else(|| {
            let activities = Vec::new();
            found.push(Work {
                project,
                activities,
            });
            found.len() - 1
        });
        let activities = &mut found[index].activities;
        if !activities.iter().any(|(id, _)| *id == activity) {
            activities.push((activity, statistic.empty(user)?));
        }
        let key = match statistic.unit {
            Unit::Day => text(&row.field("date")).unwrap_or_default(),
            Unit::Month => row.key(Unit::Month),
        };
        let mut activities = activities.iter_mut();
        let entry = activities.find(|(id, _)| *id == activity);
        if let Some(date) = entry.and_then(|(_, entry)| entry.at(&key)) {
            row.add_to(date);
        }
    }
    Ok(users)
}
