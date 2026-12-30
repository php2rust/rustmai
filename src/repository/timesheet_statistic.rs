//! The sums of `src/Repository/TimesheetRepository.php`, and the records of
//! `src/Widget/Type/DailyWorkingTimeChart.php`.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::objects;
use super::query::Viewer;
use super::timesheet::add_permission_criteria_for_user;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::TIMESHEET;

/// Two dates, or all time.
pub type Range = Option<(DateTimeImmutable, DateTimeImmutable)>;

/// The query of `queryTimeRange($select, $begin, $end, $user)`.
fn in_range(
    manager: &EntityManager,
    select: &str,
    range: &Range,
    user: Option<i64>,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .from(TIMESHEET, "t", None)?
        .add_select(vec![select.into()])?;
    if let Some((begin, end)) = range {
        builder
            .and_where(vec![expr.gte("t.begin", ":from").into()])?
            .set_parameter("from", DateTime::object(begin.clone()), None)
            .and_where(vec![expr.lte("t.end", ":to").into()])?
            .set_parameter("to", DateTime::object(end.clone()), None);
    }
    add_user(&mut builder, user)?;
    Ok(builder)
}

fn number(builder: &QueryBuilder) -> Result<i64, Thrown> {
    let number = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&number))
}

/// `queryTimeRange($select, $begin, $end, $user)`.
fn number_in_range(
    manager: &EntityManager,
    select: &str,
    range: &Range,
    user: Option<i64>,
) -> Result<i64, Thrown> {
    number(&in_range(manager, select, range, user)?)
}

fn add_user(builder: &mut QueryBuilder, user: Option<i64>) -> Result<(), Thrown> {
    if let Some(user) = user {
        builder
            .and_where(vec!["t.user = :user".into()])?
            .set_parameter("user", user, None);
    }
    Ok(())
}

/// `getDurationForTimeRange($begin, $end, $user)`.
///
/// # Errors
///
/// What the database reports.
pub fn duration(manager: &EntityManager, range: &Range, user: Option<i64>) -> Result<i64, Thrown> {
    number_in_range(manager, "COALESCE(SUM(t.duration), 0)", range, user)
}

/// The time of a user in the records that the signed-in user can see
/// (`getUserStatistics($user, $currentUser)`).
///
/// # Errors
///
/// What the database reports.
pub fn visible_duration(
    database: &RequestDatabase,
    range: &Range,
    user: i64,
    viewer: &Viewer,
) -> Result<i64, Thrown> {
    let select = "COALESCE(SUM(t.duration), 0)";
    let mut builder = in_range(database.manager()?, select, range, Some(user))?;
    add_permission_criteria_for_user(database, &mut builder, viewer)?;
    number(&builder)
}

/// `findFirstRecordDate($user)` of `TimesheetStatisticService`, as text.
///
/// # Errors
///
/// What the database reports.
pub fn first_date(manager: &EntityManager, user: i64) -> Result<Option<String>, Thrown> {
    let builder = in_range(manager, "MIN(t.date)", &None, Some(user))?;
    let date = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(text(&date))
}

/// How many records a user has.
///
/// # Errors
///
/// What the database reports.
pub fn records(manager: &EntityManager, user: i64) -> Result<i64, Thrown> {
    number_in_range(manager, "COUNT(t.id)", &None, Some(user))
}

/// `countActiveUsers($begin, $end)`: how many users have a record.
///
/// # Errors
///
/// What the database reports.
pub fn active_users(manager: &EntityManager, range: &Range) -> Result<i64, Thrown> {
    number_in_range(manager, "COUNT(DISTINCT(t.user))", range, None)
}

/// `countActiveEntries()`: how many records run.
///
/// # Errors
///
/// What the database reports.
pub fn active_records(manager: &EntityManager) -> Result<i64, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![expr.count("t").into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![expr.is_null("t.end").into()])?;
    let number = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&number))
}

/// `getRevenue($begin, $end, $user)`: what customers pay, by currency.
///
/// # Errors
///
/// What the database reports.
pub fn revenue(
    manager: &EntityManager,
    range: &Range,
    user: Option<i64>,
) -> Result<PhpArray, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .from(TIMESHEET, "t", None)?
        .add_select(vec!["COALESCE(SUM(t.rate), 0) as revenue".into()])?
        .add_select(vec!["c.currency as currency".into()])?
        .left_join("t.project", "p", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?
        .group_by(&["c.currency"])?
        .and_where(vec![expr.eq("t.billable", ":billable").into()])?
        .set_parameter("billable", true, None);
    if let Some((begin, end)) = range {
        let is_between = expr.between("t.begin", ":from", ":to")?;
        builder
            .and_where(vec![is_between.into()])?
            .set_parameter("from", DateTime::object(begin.clone()), None)
            .set_parameter("to", DateTime::object(end.clone()), None);
    }
    add_user(&mut builder, user)?;
    let mut revenue = PhpArray::new();
    if let Value::Array(rows) = run_now(builder.get_query()?.get_array_result())? {
        for row in rows.values().filter_map(Value::as_array) {
            let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
            let currency = text(&field("currency")).unwrap_or_default();
            revenue.insert(currency.as_str(), to_float(&field("revenue")).into());
        }
    }
    Ok(revenue)
}

/// The records of a user on some days that do not run, with their activities,
/// projects and customers.
///
/// # Errors
///
/// What the database reports.
pub fn stopped_records(
    manager: &EntityManager,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
    user: i64,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec!["t, p, a, c".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![expr.between("t.date", ":begin", ":end")?.into()])?
        .and_where(vec![expr.eq("t.user", ":user").into()])?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .set_parameter("begin", begin.format("Y-m-d"), None)
        .set_parameter("end", end.format("Y-m-d"), None)
        .set_parameter("user", user, None)
        .left_join("t.activity", "a", None, None, None)?
        .left_join("t.project", "p", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?;
    objects(&builder)
}
