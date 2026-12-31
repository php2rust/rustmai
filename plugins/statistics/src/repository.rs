//! `getYearStatistics($datePeriod, $users)` of `Controller/StatisticsController.php`.

use kimai_rs::date_time_factory::in_utc;
use kimai_rs::doctrine::mapping::{ACTIVITY, TIMESHEET, USER};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;

/// The values of a row.
const COLUMNS: [&str; 8] = [
    "COALESCE(SUM(t.duration), 0) as duration",
    "DATE(t.date) as day",
    "min(t.begin) as min_date",
    "max(t.end) as max_date",
    "t.category",
    "t.billable",
    "a.id as activity_id",
    "u.id as user_id",
];
/// What the records of a row have in common.
const GROUPS: [&str; 5] = ["day", "t.category", "t.billable", "a.id", "u.id"];

/// The sums of the records that start in this period, for these users or for
/// all of them.
pub(crate) fn days(
    manager: &EntityManager,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
    users: Option<&[i64]>,
) -> Result<Value, Thrown> {
    if users.is_some_and(<[i64]>::is_empty) {
        return Ok(PhpArray::new().into());
    }
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    let with = Some("WITH");
    let columns = COLUMNS.map(Value::from).to_vec();
    builder
        .select(columns)?
        .from(TIMESHEET, "t", None)?
        .left_join(ACTIVITY, "a", with, Some("a.id = t.activity".into()), None)?
        .left_join(USER, "u", with, Some("u.id = t.user".into()), None)?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .and_where(vec![expr.between("t.begin", ":begin", ":end")?.into()])?
        .set_parameter("begin", in_utc(begin)?, None)
        .set_parameter("end", in_utc(end)?, None);
    for group in GROUPS {
        builder.add_group_by(&[group])?;
    }
    if let Some(users) = users {
        let users = PhpArray::list(users.iter().copied().map(Value::Int));
        builder
            .and_where(vec![expr.r#in("t.user", ":users")?.into()])?
            .set_parameter("users", users, None);
    }
    run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))
}
