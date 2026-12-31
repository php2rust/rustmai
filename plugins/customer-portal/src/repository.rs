//! `Repository/SharedProjectTimesheetRepository.php` and the queries of
//! `Service/ViewService.php`.

use std::collections::BTreeMap;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::doctrine::getters::local_date;
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT, TIMESHEET};
use kimai_rs::pagination::{Page, Pagination};
use kimai_rs::repository::query::{BaseQuery, Order, ProjectQuery, TimesheetQuery, Viewer};
use kimai_rs::repository::{objects, project, timesheet};
use kimai_rs::twig::object::view_object;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::PORTAL;
use crate::time_record::{MergeMode, TimeRecord};

const MONTHS: i64 = 12;

/// `findAllSharedProjects($baseQuery)`.
pub(crate) fn find_all(database: &RequestDatabase, query: &BaseQuery) -> Result<Page, Thrown> {
    let manager = database.manager()?;
    let mut count = manager.create_query_builder();
    count
        .select(vec!["COUNT(spt.id)".into()])?
        .from(PORTAL, "spt", None)?;
    let count = run_now(count.get_query()?.get_single_scalar_result())?;
    let pagination = Pagination::new(to_int(&count), query.page_size, query.page);
    let mut builder = manager.create_query_builder();
    let with = Some("WITH");
    builder
        .select(vec!["spt".into()])?
        .from(PORTAL, "spt", None)?
        .left_join(PROJECT, "p", with, Some("spt.project = p".into()), None)?
        .left_join(CUSTOMER, "c", with, Some("spt.customer = c".into()), None)?
        .order_by("p.name, c.name, spt.shareKey", Some("ASC".into()))?
        .set_first_result(Some(pagination.offset()))
        .set_max_results(Some(query.page_size))?;
    Ok(Page {
        pagination,
        records: objects(&builder)?,
    })
}

/// `findByShareKey($shareKey)`.
pub(crate) fn find_by_key(
    database: &RequestDatabase,
    share_key: &str,
) -> Result<Option<Object>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["spt".into()])?
        .from(PORTAL, "spt", None)?
        .and_where(vec!["spt.shareKey = :shareKey".into()])?
        .set_max_results(Some(1))?
        .set_parameter("shareKey", share_key, None);
    Ok(objects(&builder)?.into_iter().next())
}

/// `getProjects($sharedProject)`: the project of the portal, or the visible
/// ones of its customer.
pub(crate) fn projects(database: &RequestDatabase, portal: &Object) -> Result<Vec<Object>, Thrown> {
    if let Some(project) = related(portal, "project")? {
        return Ok(vec![project]);
    }
    let Some(customer) = related(portal, "customer")? else {
        let message = "Unsupported, needs a customer";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    };
    // The guest has no teams that limit the list.
    let mut query = ProjectQuery::new(Viewer {
        id: 0,
        sees_all_data: true,
        teams: Vec::new(),
    });
    query.customers = vec![id(&customer)?];
    project::find_all(database.manager()?, &query)
}

/// The first and the last second of a month.
fn month_dates(year: i64, month: i64) -> Result<[DateTimeImmutable; 2], Thrown> {
    let date = |text: &str, base: Option<&DateTimeImmutable>| {
        let date = match base {
            Some(base) => base.modify(text),
            None => DateTimeImmutable::new(text, None),
        };
        date.map_err(|error| thrown(&error))
    };
    let month = month.clamp(1, MONTHS);
    let begin = date(&format!("{year}-{month}-01 00:00:00"), None)?;
    let end = date("+1 month -1 second", Some(&begin))?;
    Ok([begin, end])
}

/// `getTimeRecords($sharedProject, $year, $month, $limitProject)`: the lines,
/// ordered by the day, the name of the user and the time.
pub(crate) fn time_records(
    database: &RequestDatabase,
    portal: &Object,
    (year, month): (i64, i64),
    project: Option<&Object>,
) -> Result<Vec<TimeRecord>, Thrown> {
    let mut query = TimesheetQuery::new(None);
    let [begin, end] = month_dates(year, month)?;
    (query.begin, query.end) = (Some(begin), Some(end));
    let projects = match project {
        Some(project) => vec![project.clone()],
        None => projects(database, portal)?,
    };
    if projects.is_empty() {
        return Ok(Vec::new());
    }
    query.projects = projects.iter().map(id).collect::<Result<_, _>>()?;
    query.base.order = Order::Ascending;

    let mode = MergeMode::from_value(&read_text(portal, "recordMergeMode")?);
    let mut lines: BTreeMap<_, TimeRecord> = BTreeMap::new();
    for timesheet in timesheet::find_all(database, &query)? {
        let begin = local_date(&timesheet, "begin")?;
        let (Some(begin), Some(user)) = (begin, related(&timesheet, "user")?) else {
            continue;
        };
        let mut name = display_name_of(&user)?.to_ascii_lowercase();
        // As in PHP, two users whose names have none of these characters are
        // the same line.
        name.retain(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit());
        let merged = mode.filter(|mode| *mode != MergeMode::None);
        let time = match merged {
            Some(_) => String::new(),
            None => format!("{}{}", begin.format("H-i-s"), id(&timesheet)?),
        };
        // PHP has a number for a name with only digits.
        let name = match Key::from(name.as_str()) {
            Key::Int(number) => (number, String::new()),
            Key::Str(_) => (i64::MAX, name),
        };
        let place = (begin.format("Y-m-d"), name, time);
        if let Some(line) = lines.get_mut(&place) {
            line.add(&timesheet)?;
        } else {
            // A line with one record is the same in each mode.
            let mode = merged.unwrap_or(MergeMode::Merge);
            lines.insert(place, TimeRecord::new(&timesheet, begin, user, mode)?);
        }
    }
    Ok(lines.into_values().collect())
}

/// `new ChartStat($row)`.
fn chart_stat(duration: Value, rate: Value) -> Value {
    view_object(
        "KimaiPlugin\\CustomerPortalBundle\\Model\\ChartStat",
        [("getDuration", duration), ("getRate", rate)],
    )
}

/// The time and the money of each month of a year, or of each day of a month:
/// `getAnnualStats()` and `getMonthlyStats()`.
pub(crate) fn chart_stats(
    database: &RequestDatabase,
    portal: &Object,
    (year, month): (i64, Option<i64>),
    project: Option<&Object>,
) -> Result<Value, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let part = if month.is_some() { "DAY" } else { "MONTH" };
    builder
        .select(vec![
            format!("{part}(t.date) as part").into(),
            "SUM(t.duration) as duration".into(),
            "SUM(t.rate) as rate".into(),
        ])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["YEAR(t.date) = :year".into()])?
        .set_parameter("year", year, None)
        .group_by(&["part"])?;
    if let Some(month) = month {
        builder
            .and_where(vec!["MONTH(t.date) = :month".into()])?
            .set_parameter("month", month, None);
    }
    if let Some(project) = project {
        builder
            .and_where(vec!["t.project = :project".into()])?
            .set_parameter("project", id(project)?, None);
    } else {
        let customer = related(portal, "customer")?.as_ref().map(id).transpose()?;
        builder
            .inner_join("t.project", "p", None, None, None)?
            .and_where(vec!["p.customer = :customer".into()])?
            .set_parameter("customer", customer.map_or(Value::Null, Value::Int), None);
    }
    let last = match month {
        // The first day has the text of PHP, so that a month that does not
        // exist is the same error.
        Some(month) => DateTimeImmutable::new(&format!("{year}-{month}-01"), None)
            .map(|first| to_int(&first.format("t").into()))
            .map_err(|error| thrown(&error))?,
        None => MONTHS,
    };
    let mut stats: PhpArray = (1..=last)
        .map(|part| (part, chart_stat(0.into(), 0.0.into())))
        .collect();
    let rows = run_now(builder.get_query()?.get_array_result())?;
    for row in rows.as_array().into_iter().flat_map(PhpArray::values) {
        let value = |name: &str| {
            let row = row.as_array();
            let value = row.and_then(|row| row.get(&Key::from(name)));
            value.cloned().unwrap_or_default()
        };
        let duration = Value::Int(to_int(&value("duration")));
        stats.insert(to_int(&value("part")), chart_stat(duration, value("rate")));
    }
    Ok(stats.into())
}
