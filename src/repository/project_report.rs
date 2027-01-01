//! The queries of `src/Project/ProjectStatisticService.php`: the projects of
//! the reports, and the sums of their records.

use std::array;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::add_project_permissions;
use super::list;
use super::project::{load, projects};
use super::query::Viewer;
use super::statistic::Row;
use super::timesheet::add_permission_criteria_for_user;
use crate::date_time_factory::in_utc;
use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TIMESHEET};
use crate::reporting::statistic::Amounts;

/// Which budget a project has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BudgetFilter {
    #[default]
    All,
    Without,
    /// Of any type.
    With,
    /// One for the whole project.
    Full,
    Monthly,
}

/// `ProjectDateRangeQuery` and `ProjectViewQuery`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Filter {
    pub customer: Option<i64>,
    pub budget: BudgetFilter,
    /// Also the projects without a record.
    pub includes_no_work: bool,
}

/// The visible projects of visible customers.
fn visible(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = projects(manager)?;
    let expr = builder.expr();
    builder
        .and_where(vec![expr.eq("p.visible", true).into()])?
        .and_where(vec![expr.eq("c.visible", true).into()])?;
    Ok(builder)
}

fn add_customer(builder: &mut QueryBuilder, filter: &Filter) -> Result<(), Thrown> {
    if let Some(customer) = filter.customer {
        let is_customer = builder.expr().eq("p.customer", ":customer");
        builder
            .and_where(vec![is_customer.into()])?
            .set_parameter("customer", customer, None);
    }
    Ok(())
}

fn add_budget(builder: &mut QueryBuilder, filter: BudgetFilter) -> Result<(), Thrown> {
    let expr = builder.expr();
    match filter {
        BudgetFilter::All => return Ok(()),
        BudgetFilter::Without => {
            let without = expr.and_x(vec![
                expr.eq("p.budget", 0).into(),
                expr.eq("p.timeBudget", 0).into(),
            ])?;
            builder.and_where(vec![without.into()])?;
            return Ok(());
        }
        BudgetFilter::With | BudgetFilter::Full | BudgetFilter::Monthly => {}
    }
    let with = expr.or_x(vec![
        expr.gt("p.budget", 0).into(),
        expr.gt("p.timeBudget", 0).into(),
    ])?;
    builder.and_where(vec![with.into()])?;
    if filter == BudgetFilter::Full {
        builder.and_where(vec![expr.is_null("p.budgetType").into()])?;
    } else if filter == BudgetFilter::Monthly {
        builder
            .and_where(vec![expr.eq("p.budgetType", ":typeMonth").into()])?
            .set_parameter("typeMonth", "month", None);
    }
    Ok(())
}

/// The records of the project `p`.
fn records(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec!["1".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["p = t.project".into()])?;
    Ok(builder)
}

/// `findInactiveProjects($query)`: the projects without a record since a date.
///
/// # Errors
///
/// What the database reports.
pub fn find_inactive(
    manager: &EntityManager,
    viewer: &Viewer,
    since: &DateTimeImmutable,
    now: &DateTimeImmutable,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = visible(manager)?;
    let expr = builder.expr();
    let mut newer = records(manager)?;
    newer.and_where(vec![expr.gte("t.begin", ":begin").into()])?;
    let is_active = expr.exists(newer.get_dql()?);
    let has_started = expr.or_x(vec![
        expr.is_null("p.start").into(),
        expr.lte("p.start", ":project_start").into(),
    ])?;
    let has_not_ended = expr.or_x(vec![
        expr.is_null("p.end").into(),
        expr.gte("p.end", ":project_end").into(),
    ])?;
    builder
        .and_where(vec![expr.not(is_active).into()])?
        .and_where(vec![has_started.into()])?
        .and_where(vec![has_not_ended.into()])?
        .set_parameter("project_start", DateTime::object(now.clone()), None)
        .set_parameter("project_end", DateTime::object(now.clone()), None)
        .set_parameter("begin", DateTime::object(since.clone()), None);
    add_project_permissions(&mut builder, viewer)?;
    load(manager, builder)
}

/// `findProjectsForDateRange($query, $dateRange)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_for_date_range(
    manager: &EntityManager,
    viewer: &Viewer,
    filter: &Filter,
    [begin, end]: [&DateTimeImmutable; 2],
) -> Result<Vec<Object>, Thrown> {
    let mut builder = visible(manager)?;
    let expr = builder.expr();
    let has_started = expr.or_x(vec![
        expr.lte("p.start", ":end").into(),
        expr.is_null("p.start").into(),
    ])?;
    let has_not_ended = expr.or_x(vec![
        expr.gte("p.end", ":begin").into(),
        expr.is_null("p.end").into(),
    ])?;
    builder
        .and_where(vec![has_started.into()])?
        .and_where(vec![has_not_ended.into()])?
        .set_parameter("begin", DateTime::object(begin.clone()), None)
        .set_parameter("end", DateTime::object(end.clone()), None);
    if !filter.includes_no_work {
        let mut work = records(manager)?;
        work.and_where(vec![expr.between("t.begin", ":begin", ":end")?.into()])?;
        builder.and_where(vec![expr.exists(work.get_dql()?).into()])?;
    }
    add_budget(&mut builder, filter.budget)?;
    add_customer(&mut builder, filter)?;
    add_project_permissions(&mut builder, viewer)?;
    load(manager, builder)
}

/// `findProjectsForView($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_for_view(
    manager: &EntityManager,
    viewer: &Viewer,
    filter: &Filter,
    today: &DateTimeImmutable,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = visible(manager)?;
    let expr = builder.expr();
    let has_not_ended = expr.or_x(vec![
        expr.is_null("p.end").into(),
        expr.gte("p.end", ":project_end").into(),
    ])?;
    builder
        .and_where(vec![has_not_ended.into()])?
        .add_group_by(&["p"])?
        .set_parameter("project_end", DateTime::object(today.clone()), None);
    if !filter.includes_no_work {
        builder
            .left_join(
                TIMESHEET,
                "t",
                Some("WITH"),
                Some("p.id = t.project".into()),
                None,
            )?
            .and_having(vec![expr.gt("SUM(t.duration)", 0).into()])?;
    }
    add_budget(&mut builder, filter.budget)?;
    add_customer(&mut builder, filter)?;
    add_project_permissions(&mut builder, viewer)?;
    load(manager, builder)
}

/// The dates of the records that a report about the work in projects sums up.
#[derive(Debug, Clone, Copy)]
pub enum Dates<'a> {
    All,
    Day(&'a DateTimeImmutable),
    Between(&'a DateTimeImmutable, &'a DateTimeImmutable),
}

/// The time and the last day of the records of a project.
pub struct Work {
    pub project: i64,
    pub duration: i64,
    pub last_day: Value,
}

/// The queries of `getProjectView()`: the work in some projects.
///
/// # Errors
///
/// What the database reports.
pub fn work(
    manager: &EntityManager,
    projects: &[i64],
    dates: Dates<'_>,
    period: &Period,
) -> Result<Vec<Work>, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec!["IDENTITY(t.project) AS id".into()])?
        .add_select(vec!["COALESCE(SUM(t.duration), 0) AS duration".into()])?
        .add_select(vec!["MAX(t.date) as lastRecord".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![expr.r#in("t.project", ":project")?.into()])?
        .group_by(&["t.project"])?
        .set_parameter("project", list(projects), None);
    period.add_to(&mut builder)?;
    let mut set = |name, date: &DateTimeImmutable| {
        builder.set_parameter(name, DateTime::object(date.clone()), None);
    };
    // The parameters also have a time, as in the original, so a record of
    // today only counts at midnight in UTC.
    let condition = match dates {
        Dates::All => None,
        Dates::Day(day) => {
            set("start_date", day);
            Some("DATE(t.date) = :start_date")
        }
        Dates::Between(begin, end) => {
            set("start_date", begin);
            set("end_date", end);
            Some("DATE(t.date) BETWEEN :start_date AND :end_date")
        }
    };
    if let Some(condition) = condition {
        builder.and_where(vec![condition.into()])?;
    }
    let rows = Row::all(&builder)?.into_iter();
    let rows = rows.map(|row| Work {
        project: row.number("id"),
        duration: row.number("duration"),
        last_day: row.field("lastRecord"),
    });
    Ok(rows.collect())
}

/// The records of a project that a query sums up.
#[derive(Debug, Clone, Copy)]
pub enum Records<'a> {
    All,
    /// Only those that have an end.
    Ended,
    /// Only those that a user can see.
    VisibleTo(&'a Viewer),
}

/// The first and the last day of the records, as `Y-m-d`.
#[derive(Debug, Clone, Default)]
pub struct Period {
    pub first: Option<String>,
    pub last: Option<String>,
}

impl Period {
    /// Adds the days to a query about the records `t`.
    fn add_to(&self, builder: &mut QueryBuilder) -> Result<(), Thrown> {
        for (day, name, condition) in [
            (&self.first, "first_day", "t.date >= :first_day"),
            (&self.last, "last_day", "t.date <= :last_day"),
        ] {
            if let Some(day) = day {
                builder
                    .and_where(vec![condition.into()])?
                    .set_parameter(name, day.as_str(), None);
            }
        }
        Ok(())
    }

    /// A part of the period is in a year.
    pub fn overlaps(&self, year: i64) -> bool {
        let year = format!("{year:04}");
        let of = |day: &Option<String>| day.as_ref().map(|day| day.chars().take(4).collect());
        let (first, last): (Option<String>, Option<String>) = (of(&self.first), of(&self.last));
        first.is_none_or(|first| first <= year) && last.is_none_or(|last| last >= year)
    }
}

/// The time of the records in a report.
#[derive(Debug, Clone, Copy)]
pub enum Time<'a> {
    Always,
    /// In the time zone of each record.
    Year(i64),
    /// The first and the last moment of the begin.
    Between(&'a [DateTimeImmutable; 2]),
}

/// The sums of the records that have the same values.
#[derive(Debug, Clone, Copy)]
pub struct Sum<const N: usize> {
    /// The values that the records share.
    pub key: [i64; N],
    pub is_billable: bool,
    pub amounts: Amounts,
}

/// Adds the sums to a query about the records `t`.
fn select_amounts(builder: &mut QueryBuilder) -> Result<(), Thrown> {
    builder
        .select(vec!["COALESCE(SUM(t.duration), 0) as duration".into()])?
        .add_select(vec!["COALESCE(SUM(t.rate), 0) as rate".into()])?
        .add_select(vec![
            "COALESCE(SUM(t.internalRate), 0) as internalRate".into(),
        ])?
        .from(TIMESHEET, "t", None)?;
    Ok(())
}

/// The queries of `getProjectsDetails()`: the sums for each value of some
/// expressions.
///
/// # Errors
///
/// What the database reports.
pub fn sums<const N: usize>(
    database: &RequestDatabase,
    (project, period): (i64, &Period),
    records: Records<'_>,
    columns: [&str; N],
    time: Time<'_>,
) -> Result<Vec<Sum<N>>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    select_amounts(&mut builder)?;
    builder
        .add_select(vec!["t.billable as billable".into()])?
        .and_where(vec!["t.project = :project".into()])?
        .set_parameter("project", project, None)
        .add_group_by(&["billable"])?;
    period.add_to(&mut builder)?;
    match records {
        Records::All => {}
        Records::Ended => {
            builder.and_where(vec!["t.end IS NOT NULL".into()])?;
        }
        Records::VisibleTo(viewer) => {
            add_permission_criteria_for_user(database, &mut builder, viewer)?;
        }
    }
    let names: [_; N] = array::from_fn(|index| format!("key{index}"));
    for (name, column) in names.iter().zip(columns) {
        builder
            .add_select(vec![format!("{column} as {name}").into()])?
            .add_group_by(&[name.as_str()])?;
    }
    match time {
        Time::Always => {}
        Time::Year(year) => {
            builder
                .and_where(vec!["YEAR(t.date) = :year".into()])?
                .set_parameter("year", year, None);
        }
        Time::Between([begin, end]) => {
            builder
                .and_where(vec!["t.begin BETWEEN :begin AND :end".into()])?
                .set_parameter("begin", in_utc(begin)?, None)
                .set_parameter("end", in_utc(end)?, None);
        }
    }
    let rows = Row::all(&builder)?.into_iter();
    let rows = rows.map(|row| Sum {
        key: array::from_fn(|index| row.number(&names[index])),
        is_billable: row.field("billable").is_truthy(),
        amounts: row.amounts(),
    });
    Ok(rows.collect())
}

/// The records that the report about the projects of customers sums up.
#[derive(Debug, Clone, Copy)]
pub struct CustomerQuery<'a> {
    pub begin: &'a DateTimeImmutable,
    pub end: &'a DateTimeImmutable,
    pub users: &'a [i64],
    pub customer: Option<i64>,
    pub viewer: &'a Viewer,
}

/// The first query of `getGroupedByCustomerProjectActivityUser()`: the sums
/// by project, activity and user.
///
/// # Errors
///
/// What the database reports.
pub fn by_activity_and_user(
    database: &RequestDatabase,
    query: &CustomerQuery<'_>,
) -> Result<Vec<([i64; 3], Amounts)>, Thrown> {
    let manager = database.manager()?;
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    select_amounts(&mut builder)?;
    builder
        .add_select(vec!["IDENTITY(t.user) as user".into()])?
        .add_select(vec!["IDENTITY(t.activity) as activity".into()])?
        .add_select(vec!["IDENTITY(t.project) as project".into()])?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .and_where(vec![expr.between("t.begin", ":begin", ":end")?.into()])?
        .and_where(vec![expr.r#in("t.user", ":user")?.into()])?
        .set_parameter("begin", DateTime::object(query.begin.clone()), None)
        .set_parameter("end", DateTime::object(query.end.clone()), None)
        .set_parameter("user", list(query.users), None)
        .add_group_by(&["project"])?
        .add_group_by(&["activity"])?
        .add_group_by(&["user"])?;
    add_permission_criteria_for_user(database, &mut builder, query.viewer)?;
    if let Some(customer) = query.customer {
        let mut projects = manager.create_query_builder();
        projects
            .select(vec!["p.id".into()])?
            .from(PROJECT, "p", None)?
            .and_where(vec!["p.customer = :customer".into()])?
            .set_parameter("customer", customer, None);
        let projects = Row::all(&projects)?;
        let projects: Vec<_> = projects.iter().map(|row| row.number("id")).collect();
        builder
            .and_where(vec![expr.r#in("t.project", ":project")?.into()])?
            .set_parameter("project", list(&projects), None);
    }
    let rows = Row::all(&builder)?.into_iter();
    let rows = rows.map(|row| {
        let key = ["project", "activity", "user"].map(|name| row.number(name));
        (key, row.amounts())
    });
    Ok(rows.collect())
}

/// Some columns of the activities, by their ids.
///
/// # Errors
///
/// What the database reports.
pub fn activity_names(manager: &EntityManager, ids: &[i64]) -> Result<PhpArray, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("a.id", ":id")?;
    builder
        .select(vec!["a.id, a.name".into()])?
        .from(ACTIVITY, "a", Some("a.id"))?
        .and_where(vec![is_wanted.into()])?
        .set_parameter("id", list(ids), None);
    rows_by_id(&builder)
}

/// Some columns of the projects and of their customers, by the ids of the
/// projects.
///
/// # Errors
///
/// What the database reports.
pub fn project_names(manager: &EntityManager, ids: &[i64]) -> Result<PhpArray, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("p.id", ":id")?;
    let columns = "p.id, p.name, c.id as customer_id, c.name as customer, c.currency";
    let is_customer = Some("c.id = p.customer".into());
    builder
        .select(vec![columns.into()])?
        .from(PROJECT, "p", Some("p.id"))?
        .left_join(CUSTOMER, "c", Some("WITH"), is_customer, None)?
        .and_where(vec![is_wanted.into()])?
        .set_parameter("id", list(ids), None);
    rows_by_id(&builder)
}

fn rows_by_id(builder: &QueryBuilder) -> Result<PhpArray, Thrown> {
    let rows = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    Ok(rows.as_array().cloned().unwrap_or_default())
}
