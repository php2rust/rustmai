//! `Controller/DeviationsController.php`, `Service/DeviationService.php`,
//! `Service/NameLookup.php` and `Model/DeviationRow.php`: the plans beside the
//! records.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::hours::{format, from_seconds, nullable, percent, plain, round, share, sum};
use crate::page::{Texts, csv, query, selected_view, views};
use crate::scope::{Scope, column, column_number, column_text, label, marks};
use crate::week::{self, DAY, Dates, weeks_between};
use crate::{DEVIATIONS, PERMISSION, records};

const CLASS: &str = "KimaiPlugin\\WeeklyPlanningBundle\\Controller\\DeviationsController";
const MAX_WEEKS: i64 = 26;
const VIEWS: [(&str, &str); 4] = [
    ("detail", "weekly_planning.view.detail"),
    ("status", "weekly_planning.view.status"),
    ("person", "weekly_planning.view.person"),
    ("customer", "weekly_planning.view.customer"),
];
const CSV_TITLES: [&str; 9] = [
    "weekly_planning.week",
    "weekly_planning.person",
    "customer",
    "project",
    "weekly_planning.summary.planned_hours",
    "weekly_planning.actual_hours",
    "weekly_planning.deviation",
    "weekly_planning.deviation_percent",
    "weekly_planning.status",
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// How the records fit the plan.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Status {
    name: &'static str,
    label: &'static str,
    color: &'static str,
}

const MATCHED: Status = Status {
    name: "matched",
    label: "weekly_planning.deviation_status.matched",
    color: "green",
};
const OVER: Status = Status {
    name: "over",
    label: "weekly_planning.deviation_status.over",
    color: "red",
};
const UNDER: Status = Status {
    name: "under",
    label: "weekly_planning.deviation_status.under",
    color: "secondary",
};
const UNPLANNED: Status = Status {
    name: "unplanned",
    label: "weekly_planning.deviation_status.unplanned",
    color: "orange",
};
const NOT_EXECUTED: Status = Status {
    name: "not_executed",
    label: "weekly_planning.deviation_status.not_executed",
    color: "secondary",
};
const ALL: [Status; 5] = [MATCHED, OVER, UNDER, UNPLANNED, NOT_EXECUTED];

/// `statusFor($assigned, $actual)`. Both numbers have two places.
fn status_of(assigned: f64, actual: f64) -> Status {
    let (planned, done) = (assigned > 0.0, actual > 0.0);
    match actual.total_cmp(&assigned) {
        _ if done && assigned == 0.0 => UNPLANNED,
        _ if planned && actual == 0.0 => NOT_EXECUTED,
        std::cmp::Ordering::Equal => MATCHED,
        std::cmp::Ordering::Greater => OVER,
        std::cmp::Ordering::Less => UNDER,
    }
}

/// `DeviationRow`: the hours of a user for a project in a week.
struct Row {
    week: String,
    user: i64,
    person: String,
    project: String,
    customer_id: i64,
    customer: String,
    assigned: f64,
    actual: f64,
}

impl Row {
    fn deviation(&self) -> f64 {
        round(self.actual - self.assigned)
    }

    fn percent(&self) -> Option<f64> {
        share(self.deviation(), self.assigned)
    }

    fn status(&self) -> Status {
        status_of(self.assigned, self.actual)
    }

    fn value(&self) -> Result<Value, Thrown> {
        let week = DateTimeImmutable::new(&self.week, None).map_err(|error| thrown(&error))?;
        let status = self.status();
        Ok(php_array![
            "weekStart" => DateTime::object(week),
            "userName" => self.person.as_str(),
            "projectLabel" => self.project.as_str(),
            "deviation" => self.deviation(),
            "assignedFormatted" => format(self.assigned),
            "actualFormatted" => format(self.actual),
            "deviationFormatted" => format(self.deviation()),
            "percentFormatted" => percent(self.percent()),
            "statusColor" => status.color,
            "statusLabel" => status.label,
        ]
        .into())
    }
}

/// `users($ids)`: the names, also of users who are disabled now.
fn user_names(
    database: &RequestDatabase,
    ids: &HashSet<i64>,
) -> Result<HashMap<i64, String>, Thrown> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let statement = format!(
        "SELECT id, COALESCE(NULLIF(alias, ''), username) AS name FROM kimai2_users \
         WHERE id IN ({})",
        marks(ids.len())
    );
    let ids = PhpArray::list(ids.iter().map(|id| Value::Int(*id)));
    let rows = database.rows(&statement, &ids)?;
    let names = rows.iter();
    Ok(names
        .map(|row| (column_number(row, "id"), column_text(row, "name")))
        .collect())
}

/// The name of a project, and its customer.
#[derive(Clone)]
struct Project {
    name: String,
    customer_id: i64,
    customer: String,
}

/// `projects($ids)`.
fn project_names(
    database: &RequestDatabase,
    ids: &HashSet<i64>,
) -> Result<HashMap<i64, Project>, Thrown> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let statement = format!(
        "SELECT p.id, p.name, c.id AS customer_id, c.name AS customer FROM kimai2_projects p \
         INNER JOIN kimai2_customers c ON c.id = p.customer_id WHERE p.id IN ({})",
        marks(ids.len())
    );
    let ids = PhpArray::list(ids.iter().map(|id| Value::Int(*id)));
    let rows = database.rows(&statement, &ids)?;
    let projects = rows.iter().map(|row| {
        let project = Project {
            name: column_text(row, "name"),
            customer_id: column_number(row, "customer_id"),
            customer: column_text(row, "customer"),
        };
        (column_number(row, "id"), project)
    });
    Ok(projects.collect())
}

/// The planned hours and the recorded seconds, by the week, the user and the
/// project.
type Cells = BTreeMap<(String, i64, i64), (f64, i64)>;

/// `forRange($scope, $firstMonday, $lastMonday)`.
fn rows(
    database: &RequestDatabase,
    scope: &Scope,
    span: &[DateTimeImmutable; 2],
) -> Result<Vec<Row>, Thrown> {
    if !scope.can_plan() {
        return Ok(Vec::new());
    }
    let planned = database.rows(
        "SELECT pe.week_start AS week, pl.user_id, a.project_id, SUM(a.hours) AS hours \
         FROM kimai2_weekly_planning_allocations a \
         INNER JOIN kimai2_weekly_planning_plans pl ON pl.id = a.plan_id \
         INNER JOIN kimai2_weekly_planning_periods pe ON pe.id = pl.period_id \
         WHERE pe.week_start BETWEEN ? AND ? GROUP BY pe.week_start, pl.user_id, a.project_id",
        &php_array![span[0].format(DAY), span[1].format(DAY)],
    )?;
    let mut cells = Cells::new();
    for row in &planned {
        let user = column_number(row, "user_id");
        let key = (
            column_text(row, "week"),
            user,
            column_number(row, "project_id"),
        );
        cells.insert(key, (to_float(&column(row, "hours")), 0));
    }
    for record in records::by_week(database, span)? {
        let key = (record.week, record.user, record.project);
        if let Some((_, seconds)) = cells.get_mut(&key) {
            *seconds += record.seconds;
        } else if scope.user(record.user).is_some() {
            // Only the users of the planner show work without a plan.
            cells.insert(key, (0.0, record.seconds));
        }
    }
    cells.retain(|(_, user, project), _| scope.has_row(*user, *project));
    let names = user_names(database, &cells.keys().map(|(_, user, _)| *user).collect())?;
    let projects = project_names(database, &cells.keys().map(|(.., id)| *id).collect())?;
    let rows = cells
        .into_iter()
        .map(|((week, user, id), (hours, seconds))| {
            let project = projects.get(&id).cloned();
            let project = project.unwrap_or_else(|| Project {
                name: format!("#{id}"),
                customer_id: 0,
                customer: "?".to_owned(),
            });
            Row {
                week,
                user,
                person: names
                    .get(&user)
                    .cloned()
                    .unwrap_or_else(|| format!("#{user}")),
                project: label(&project.name, &project.customer),
                customer_id: project.customer_id,
                customer: project.customer,
                assigned: round(hours),
                actual: from_seconds(seconds),
            }
        });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|row, other| {
        let key = |row: &Row| (row.week.clone(), row.person.clone(), row.project.clone());
        key(row).cmp(&key(other))
    });
    Ok(rows)
}

/// What the address selects.
struct Filters {
    user: String,
    customer: String,
    status: String,
}

impl Filters {
    fn of(request: &RequestHandle) -> Result<Self, Throwable> {
        Ok(Self {
            user: query(request, "user")?,
            customer: query(request, "customer")?,
            status: query(request, "status")?,
        })
    }

    fn fields(&self) -> [(&'static str, &str); 3] {
        [
            ("user", &self.user),
            ("customer", &self.customer),
            ("status", &self.status),
        ]
    }

    fn has(&self, row: &Row) -> bool {
        let fits = |wanted: &str, value: &str| wanted.is_empty() || wanted == value;
        fits(&self.user, &row.user.to_string())
            && fits(&self.customer, &row.customer_id.to_string())
            && fits(&self.status, row.status().name)
    }
}

/// What both pages read.
struct Report {
    user: User,
    scope: Scope,
    span: [DateTimeImmutable; 2],
    /// The period in the address was too long.
    is_limited: bool,
    filters: Filters,
    /// All rows of the period, without the filters.
    all: Vec<Row>,
}

/// `range($request, $planner)`, and whether the period was too long.
fn range(user: &User, from: &str, to: &str) -> Result<([DateTimeImmutable; 2], bool), Thrown> {
    let mut from = match week::parse(from, user)? {
        Some(from) => from,
        None => week::current(user)?,
    };
    let mut to = week::parse(to, user)?.unwrap_or_else(|| from.clone());
    if to < from {
        (from, to) = (to, from);
    }
    let is_limited = weeks_between(&from, &to)? + 1 > MAX_WEEKS;
    if is_limited {
        to = modify(&from, &format!("+{} weeks", MAX_WEEKS - 1))?;
    }
    Ok(([from, to], is_limited))
}

impl Report {
    fn of(services: &Services, request: &RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        let user = signed_in(services)?;
        let scope = Scope::of(&services.database, &user).map_err(throwable)?;
        let (from, to) = (query(request, "from")?, query(request, "to")?);
        let (span, is_limited) = range(&user, &from, &to).map_err(throwable)?;
        Ok(Self {
            filters: Filters::of(request)?,
            all: rows(&services.database, &scope, &span).map_err(throwable)?,
            user,
            scope,
            span,
            is_limited,
        })
    }

    fn rows(&self) -> Vec<&Row> {
        self.all
            .iter()
            .filter(|row| self.filters.has(row))
            .collect()
    }

    /// `distinct($rows, $pair)`: the names by their ids, for a select box.
    fn names(&self, pair: fn(&Row) -> (i64, &str)) -> PhpArray {
        let mut names = Vec::<(i64, &str)>::new();
        for row in &self.all {
            let (id, name) = pair(row);
            if !names.iter().any(|(known, _)| *known == id) {
                names.push((id, name));
            }
        }
        names.sort_by(|(_, name), (_, other)| strnatcasecmp(name.as_bytes(), other.as_bytes()));
        let names = names.into_iter();
        names.map(|(id, name)| (id, Value::from(name))).collect()
    }

    /// The parameters of the address, for the links.
    fn query(&self) -> PhpArray {
        let [from, to] = &self.span;
        let mut query = php_array!["from" => from.format(DAY), "to" => to.format(DAY)];
        for (name, value) in self.filters.fields() {
            if !value.is_empty() && value != "0" {
                query.insert(name, value.into());
            }
        }
        query
    }
}

fn count<'a>(rows: impl Iterator<Item = &'a Row>) -> i64 {
    i64::try_from(rows.count()).unwrap_or(i64::MAX)
}

/// `summary($rows)`.
fn summary(rows: &[&Row]) -> PhpArray {
    let total = |of: fn(&Row) -> f64| format(round(sum(rows.iter().map(|row| of(row)))));
    let with = |status| {
        count(
            rows.iter()
                .copied()
                .filter(move |row| row.status() == status),
        )
    };
    let users: HashSet<_> = rows.iter().map(|row| row.user).collect();
    php_array![
        "assigned" => total(|row| row.assigned),
        "actual" => total(|row| row.actual),
        "deviation" => total(Row::deviation),
        "absolute" => total(|row| row.deviation().abs()),
        "matched" => with(MATCHED),
        "unplanned" => with(UNPLANNED),
        "people" => i64::try_from(users.len()).unwrap_or(i64::MAX),
    ]
}

/// `group($rows, $key)`: the sums by a name. The largest deviation is first.
fn groups(rows: &[&Row], name: fn(&Row) -> &str) -> PhpArray {
    let mut groups = Vec::<(&str, Vec<&Row>)>::new();
    for row in rows {
        let known = groups.iter_mut();
        let known = known.into_iter().find(|(known, _)| *known == name(row));
        if let Some((_, rows)) = known {
            rows.push(row);
        } else {
            groups.push((name(row), vec![row]));
        }
    }
    let total = |rows: &[&Row], of: fn(&Row) -> f64| sum(rows.iter().map(|row| of(row)));
    groups.sort_by(|(_, rows), (_, others)| {
        let deviation = total(rows, Row::deviation);
        total(others, Row::deviation).total_cmp(&deviation)
    });
    let groups = groups.into_iter().map(|(label, rows)| {
        let deviation = total(&rows, Row::deviation);
        Value::from(php_array![
            "label" => label,
            "count" => count(rows.iter().copied()),
            "assigned" => format(round(total(&rows, |row| row.assigned))),
            "actual" => format(round(total(&rows, |row| row.actual))),
            "deviation" => format(round(deviation)),
            "negative" => deviation < 0.0,
        ])
    });
    PhpArray::list(groups)
}

fn parameters(report: &Report, view: &str, texts: &Texts) -> Result<PhpArray, Thrown> {
    let [from, to] = &report.span;
    let error = if report.is_limited {
        let values = php_array!["%weeks%" => MAX_WEEKS.to_string()];
        Some(texts.text_with("weekly_planning.range_limited", &values)?)
    } else {
        None
    };
    let filters = report.filters.fields();
    let filters = filters.map(|(name, value)| (name, Value::from(value)));
    let labels = ALL
        .iter()
        .map(|status| (status.name, Value::from(status.label)));
    let rows = report.rows();
    let values: Result<Vec<_>, _> = rows.iter().map(|row| row.value()).collect();
    let page = PageSetup::new("weekly_planning.title.deviations").with_actions(DEVIATIONS);
    Ok(php_array![
        "page_setup" => page.value(),
        "scope" => report.scope.value(texts)?,
        "from" => from.format(DAY),
        "to" => to.format(DAY),
        "range_label" => Dates::of(&report.user).range(from, to)?,
        "error" => nullable(error),
        "views" => views(&VIEWS),
        "view" => view,
        "filters" => filters.into_iter().collect::<PhpArray>(),
        "query" => report.query(),
        "people" => report.names(|row| (row.user, &row.person)),
        "customers" => report.names(|row| (row.customer_id, &row.customer)),
        "status_labels" => labels.collect::<PhpArray>(),
        "rows" => PhpArray::list(values?),
        "multi_week" => from != to,
        "summary" => summary(&rows),
        "by_status" => groups(&rows, |row| row.status().label),
        "by_person" => groups(&rows, |row| &row.person),
        "by_customer" => groups(&rows, |row| &row.customer),
    ])
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = Report::of(services, request)?;
    let view = selected_view(request, &VIEWS)?;
    let parameters = parameters(&report, view, &Texts::of(request)).map_err(throwable)?;
    let template = "@WeeklyPlanning/deviations.html.twig";
    render(services, request, template, parameters)
}

/// `export($request)`: a file with commas.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = Report::of(services, request)?;
    let texts = Texts::of(request);
    let mut lines = Vec::new();
    for row in report.rows() {
        lines.push(vec![
            row.week.clone(),
            row.person.clone(),
            row.customer.clone(),
            row.project.clone(),
            plain(row.assigned),
            plain(row.actual),
            plain(row.deviation()),
            row.percent().map_or_default(plain),
            texts.text(row.status().label).map_err(throwable)?,
        ]);
    }
    let [from, to] = report.span.each_ref().map(|day| day.format(DAY));
    let name = format!("weekly_deviations_{from}_{to}.csv");
    csv(&name, &CSV_TITLES, lines.into_iter(), &texts)
}
