//! `Repository/ActiveProjectsRepository.php`, `Model/ActiveProjectRow.php` and
//! `Controller/ActiveProjectsController.php`: the visible projects that have
//! not ended, with the billable time of a week.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, modify, start_of_day};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::{HYDRATE_ARRAY, HYDRATE_OBJECT};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::balance::{self, EXCLUDED_ACTIVITY, is_retainer, objects};
use crate::month::to_seconds;
use crate::page::{month_of, project, text_of};
use crate::{REPORTING, SPACES};

const CLASS: &str = "KimaiPlugin\\HappinessBundle\\Controller\\ActiveProjectsController";
/// `PARTICIPANT_DAYS`: a user with time in these days is in the list of a
/// project.
const PARTICIPANT_DAYS: i64 = 90;
/// The format of a week in a link.
const WEEK: &str = "o-\\WW";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let project = vec![Parameter::new("id")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "__invoke", vec![], show))
        .with_method(action(services, CLASS, "spent", project, spent))
}

/// The table of a project.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Ongoing,
    /// The project has a time budget.
    Fixed,
    /// The customer pays for some hours each month.
    Retainer,
}

impl Section {
    const ALL: [Self; 3] = [Self::Ongoing, Self::Fixed, Self::Retainer];

    const fn name(self) -> &'static str {
        match self {
            Self::Ongoing => "ongoing",
            Self::Fixed => "fixed",
            Self::Retainer => "retainer",
        }
    }
}

/// The values of a row of the template. All durations are in seconds.
struct Row {
    project: Object,
    section: Section,
    /// The users and their time in the week.
    participants: PhpArray,
    /// The time of the week.
    week: i64,
    /// The time budget, or the hours of the month.
    estimate: Option<i64>,
    /// The time until now, or that of the month.
    spent: i64,
    /// What the months before have left.
    saved: Option<i64>,
}

impl Row {
    fn value(self) -> Value {
        let or_null = |number: Option<i64>| number.map_or(Value::Null, Value::Int);
        let remaining = self.estimate.map(|estimate| estimate - self.spent);
        let overtime = match self.section {
            Section::Fixed => remaining.map_or(0, |remaining| (-remaining).max(0)),
            _ => 0,
        };
        php_array![
            "project" => Value::Object(self.project),
            "participants" => self.participants,
            "estimate" => or_null(self.estimate),
            "spent" => self.spent,
            "saved" => or_null(self.saved),
            "weekTotal" => self.week,
            "remaining" => or_null(remaining),
            "overtime" => overtime,
        ]
        .into()
    }
}

fn number(row: &PhpArray, name: &str) -> i64 {
    row.get(&Key::from(name)).map_or(0, to_int)
}

/// The rows of a query with these dates.
fn rows(
    database: &RequestDatabase,
    dql: &str,
    dates: &[(&str, &DateTimeImmutable)],
) -> Result<Vec<PhpArray>, Thrown> {
    let query = database.manager()?.create_query(dql);
    for (name, date) in dates {
        query.set_parameter(*name, DateTime::object((*date).clone()), None);
    }
    let rows = run_now(query.get_result(HYDRATE_ARRAY))?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    Ok(rows.filter_map(Value::as_array).cloned().collect())
}

/// `getUserTimes($weekStart)`: the users of each project by name, and the time
/// of the week.
fn user_times(
    database: &RequestDatabase,
    week: &DateTimeImmutable,
) -> Result<BTreeMap<i64, (PhpArray, i64)>, Thrown> {
    let end = modify(week, "+7 days")?;
    let since = modify(&end, &format!("-{PARTICIPANT_DAYS} days"))?;
    let dates = [("week", week), ("weekEnd", &end), ("since", &since)];
    let rows = rows(database, include_str!("user_times.dql"), &dates)?;
    let ids: BTreeSet<_> = rows.iter().map(|row| number(row, "userId")).collect();
    let ids: Vec<_> = ids.into_iter().collect();
    let mut users = BTreeMap::new();
    for user in find_by_ids(database.manager()?, USER, &ids, &[])? {
        users.insert(id(&user)?, user);
    }
    let mut projects: BTreeMap<i64, (PhpArray, i64)> = BTreeMap::new();
    for row in &rows {
        let Some(user) = users.get(&number(row, "userId")) else {
            continue;
        };
        let name = |key: &str| row.get(&Key::from(key)).and_then(text).unwrap_or_default();
        let alias = name("alias");
        let is_empty = alias.trim_matches(SPACES).is_empty();
        let name = if is_empty { name("username") } else { alias };
        let seconds = number(row, "week");
        let (participants, total) = projects.entry(number(row, "project")).or_default();
        *total += seconds;
        let participant = php_array!["user" => Value::Object(user.clone()), "seconds" => seconds];
        participants.insert(name, participant.into());
    }
    for (participants, _) in projects.values_mut() {
        participants.ksort();
    }
    Ok(projects)
}

/// What the queries for all projects give.
struct Times {
    users: BTreeMap<i64, (PhpArray, i64)>,
    /// `getTotals()`: the time of each project.
    totals: BTreeMap<i64, i64>,
}

impl Times {
    fn row(
        &mut self,
        database: &RequestDatabase,
        week: &DateTimeImmutable,
        project: Object,
    ) -> Result<Row, Thrown> {
        let id = id(&project)?;
        let (participants, total) = self.users.remove(&id).unwrap_or_default();
        let budget = to_int(&read(&project, "timeBudget")?);
        let row = Row {
            section: if budget > 0 {
                Section::Fixed
            } else {
                Section::Ongoing
            },
            participants: PhpArray::list(participants.values().cloned()),
            week: total,
            estimate: (budget > 0).then_some(budget),
            spent: self.totals.get(&id).copied().unwrap_or_default(),
            saved: None,
            project,
        };
        if !is_retainer(&row.project)? {
            return Ok(row);
        }
        let months = balance::months(database, &row.project, month_of(week)?)?;
        let month = months.last();
        Ok(Row {
            section: Section::Retainer,
            estimate: Some(to_seconds(balance::hours(&row.project)?)),
            spent: month.map_or(0, |month| to_seconds(month.logged)),
            saved: month.map(|month| to_seconds(month.opening())),
            ..row
        })
    }
}

/// `getRows($weekStart)`: a project without a budget is only there if somebody
/// worked for it in the week.
fn sections(
    database: &RequestDatabase,
    now: &DateTimeImmutable,
    week: &DateTimeImmutable,
) -> Result<PhpArray, Thrown> {
    let totals = rows(database, include_str!("spent_totals.dql"), &[])?;
    let totals = totals.iter();
    let mut times = Times {
        users: user_times(database, week)?,
        totals: totals
            .map(|row| (number(row, "project"), number(row, "spent")))
            .collect(),
    };
    let query = database
        .manager()?
        .create_query(include_str!("active_projects.dql"));
    query.set_parameter("today", DateTime::object(start_of_day(now)?), None);
    let projects = objects(&run_now(query.get_result(HYDRATE_OBJECT))?);
    let mut sections = Section::ALL.map(|section| (section, Vec::new()));
    for project in projects {
        let row = times.row(database, week, project)?;
        if row.section == Section::Ongoing && row.week == 0 {
            continue;
        }
        for (section, rows) in &mut sections {
            if *section == row.section {
                rows.push(row.value());
                break;
            }
        }
    }
    let sections = sections.into_iter();
    let sections =
        sections.map(|(section, rows)| (Key::from(section.name()), PhpArray::list(rows).into()));
    Ok(sections.collect())
}

/// The year and the week of a text such as `2026-W42`.
fn week_of(text: &str) -> Option<(i64, i64)> {
    let (year, week) = text.split_once("-W")?;
    let is_number = |text: &str| text.bytes().all(|letter| letter.is_ascii_digit());
    if year.len() != 4 || week.len() != 2 || !is_number(year) || !is_number(week) {
        return None;
    }
    let (year, week) = (year.parse().ok()?, week.parse().ok()?);
    (1..=53).contains(&week).then_some((year, week))
}

/// `parseWeek($value)`: the Monday of the week, or of this week.
fn monday(now: &DateTimeImmutable, week: &str) -> Result<DateTimeImmutable, Thrown> {
    let date = match week_of(week) {
        Some((year, week)) => now
            .set_iso_date(year, week, 1)
            .map_err(|error| thrown(&error))?,
        None => now.clone(),
    };
    start_of_day(&modify(&date, "monday this week")?)
}

/// The moment and the Monday of the week in the address.
fn week_of_page(
    services: &Services,
    request: &RequestHandle,
) -> Result<[DateTimeImmutable; 2], Throwable> {
    let user = signed_in(services)?;
    let week = request.with(|request| text_of(request.query(), "week"))?;
    let load = || {
        let now = DateTimeFactory::for_user(&user)?.date("now")?;
        let monday = monday(&now, &week)?;
        Ok::<_, Thrown>([now, monday])
    };
    load().map_err(throwable)
}

/// `__invoke($request, $repository)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, REPORTING)?;
    let [now, week] = week_of_page(services, request)?;
    let load = || {
        let this_week = monday(&now, "")?;
        Ok::<_, Thrown>(php_array![
            "report_title" => "report_active_projects",
            "week" => week.format(WEEK),
            "previous_week" => modify(&week, "-7 days")?.format(WEEK),
            "next_week" => modify(&week, "+7 days")?.format(WEEK),
            "is_current_week" => week.get_timestamp() == this_week.get_timestamp(),
            "sections" => sections(&services.database, &now, &week)?,
            "participant_days" => PARTICIPANT_DAYS,
            "week_start" => DateTime::object(week),
        ])
    };
    let parameters = load().map_err(throwable)?;
    let template = "@Happiness/reporting/active-projects.html.twig";
    render(services, request, template, parameters)
}

/// `findSpentTimesheets($project, $weekStart)` for a project without hours for
/// each month.
fn spent_records(database: &RequestDatabase, project: &Object) -> Result<Vec<Object>, Thrown> {
    let query = database
        .manager()?
        .create_query(include_str!("spent_records.dql"));
    query.set_parameter("project", id(project)?, None);
    Ok(objects(&run_now(query.get_result(HYDRATE_OBJECT))?))
}

/// `spent($project, $request, …)`: the records behind the time of a project.
fn spent(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = project(services, arguments)?;
    deny_access_unless_granted(services, REPORTING)?;
    deny_access_unless_granted(services, "view_other_timesheet")?;
    let [_, week] = week_of_page(services, request)?;
    let load = || {
        let is_retainer = is_retainer(&project)?;
        let records = if is_retainer {
            balance::records(&services.database, &project, month_of(&week)?)?
        } else {
            spent_records(&services.database, &project)?
        };
        let mut total = 0;
        for record in &records {
            total += to_int(&read(record, "duration")?);
        }
        let records = records.into_iter().map(Value::Object);
        Ok::<_, Thrown>(php_array![
            "report_title" => "report_active_projects",
            "week" => week.format(WEEK),
            "retainer_month" => if is_retainer { DateTime::object(week) } else { Value::Null },
            "excluded_activity" => EXCLUDED_ACTIVITY,
            "timesheets" => PhpArray::list(records),
            "total" => total,
            "project" => Value::Object(project),
        ])
    };
    let parameters = load().map_err(throwable)?;
    let template = "@Happiness/reporting/active-projects-spent.html.twig";
    render(services, request, template, parameters)
}
