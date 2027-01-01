//! `Controller/AssignmentsController.php`: the plans of a week, added up by
//! the user, the customer and the project.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::budget::{Forecast, Forecaster};
use crate::hours::{NOTHING, format, percent, plain, round, share, sum};
use crate::page::{Texts, csv, query, selected_view, views};
use crate::scope::{Scope, label};
use crate::week::{self, DAY, Dates};
use crate::{ASSIGNMENTS, PERMISSION, plan};

const CLASS: &str = "KimaiPlugin\\WeeklyPlanningBundle\\Controller\\AssignmentsController";
const VIEWS: [(&str, &str); 4] = [
    ("person", "weekly_planning.view.person"),
    ("customer", "weekly_planning.view.customer"),
    ("project", "weekly_planning.view.project"),
    ("detail", "weekly_planning.view.detail"),
];
const CSV_TITLES: [&str; 6] = [
    "weekly_planning.person",
    "customer",
    "project",
    "weekly_planning.assigned_hours",
    "weekly_planning.capacity",
    "weekly_planning.notes",
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// The hours of a user for a project.
struct Detail {
    user: i64,
    project_id: i64,
    person: String,
    customer: String,
    project: String,
    hours: f64,
    capacity: f64,
    notes: String,
}

impl Detail {
    fn value(&self) -> Value {
        php_array![
            "person" => self.person.as_str(),
            "customer" => self.customer.as_str(),
            "project" => self.project.as_str(),
            "hours" => self.hours,
            "capacity" => self.capacity,
            "notes" => self.notes.as_str(),
        ]
        .into()
    }
}

/// What both pages read.
struct Week {
    user: User,
    scope: Scope,
    monday: DateTimeImmutable,
    /// The translation key of the state.
    state: &'static str,
    /// By the user and the project.
    details: Vec<Detail>,
}

/// The users with their name, their hours and their capacity.
type Sum<'a> = (i64, &'a str, f64, f64);

impl Week {
    fn of(services: &Services, request: &RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        let user = signed_in(services)?;
        let wanted = query(request, "week")?;
        Self::load(services, user, &wanted).map_err(throwable)
    }

    fn load(services: &Services, user: User, wanted: &str) -> Result<Self, Thrown> {
        let database = &services.database;
        let scope = Scope::of(database, &user)?;
        let monday = match week::parse(wanted, &user)? {
            Some(monday) => monday,
            None => week::current(&user)?,
        };
        let period = plan::period(database, &monday)?;
        let mut details = Vec::new();
        for plan in plan::of_period(database, period.as_ref())? {
            let rows = plan.allocations.into_iter();
            let rows = rows.filter(|row| scope.has_row(plan.user, row.project));
            details.extend(rows.map(|row| Detail {
                user: plan.user,
                project_id: row.project,
                person: plan.person.clone(),
                project: label(&row.project_name, &row.customer),
                customer: row.customer,
                hours: row.hours,
                capacity: plan.capacity,
                notes: row.notes.unwrap_or_default(),
            }));
        }
        details.sort_by(|row, other| {
            let by_person = row.person.cmp(&other.person);
            by_person.then_with(|| row.project.cmp(&other.project))
        });
        Ok(Self {
            user,
            scope,
            monday,
            state: plan::state_label(period.as_ref()),
            details,
        })
    }

    /// The hours of each user. The largest number is first.
    fn people(&self) -> Vec<Sum<'_>> {
        let mut people = Vec::<Sum<'_>>::new();
        for row in &self.details {
            if let Some(known) = people.iter_mut().find(|(user, ..)| *user == row.user) {
                known.2 += row.hours;
            } else {
                people.push((row.user, &row.person, row.hours, row.capacity));
            }
        }
        people.sort_by(|(_, _, hours, _), (_, _, other, _)| other.total_cmp(hours));
        people
    }

    /// `summary($detail, $capacities)`.
    fn summary(&self, people: &[Sum<'_>]) -> PhpArray {
        let assigned = round(sum(self.details.iter().map(|row| row.hours)));
        let capacity = round(sum(people.iter().map(|(.., capacity)| *capacity)));
        let count = |names: Vec<&str>| {
            let names: std::collections::HashSet<_> = names.into_iter().collect();
            i64::try_from(names.len()).unwrap_or(i64::MAX)
        };
        let rows = || self.details.iter();
        php_array![
            "assigned" => format(assigned),
            "capacity" => format(capacity),
            "utilization" => percent(share(assigned, capacity).or(Some(0.0))),
            "people" => i64::try_from(people.len()).unwrap_or(i64::MAX),
            "customers" => count(rows().map(|row| row.customer.as_str()).collect()),
            "projects" => count(rows().map(|row| row.project.as_str()).collect()),
            "remaining" => format(round(capacity - assigned)),
        ]
    }

    /// `rollup($detail, $key)`: the hours of each customer or project. The
    /// largest number is first.
    fn totals(&self, name: fn(&Detail) -> &str) -> Vec<(&Detail, f64)> {
        let mut totals = Vec::<(&Detail, f64)>::new();
        for row in &self.details {
            let known = totals.iter_mut();
            let known = known
                .into_iter()
                .find(|(known, _)| name(known) == name(row));
            if let Some((last, hours)) = known {
                *hours += row.hours;
                *last = row;
            } else {
                totals.push((row, row.hours));
            }
        }
        totals.sort_by(|(_, hours), (_, other)| other.total_cmp(hours));
        totals
    }
}

/// `byPerson($detail, $capacities)`: a row.
fn person_row((_, person, hours, capacity): &Sum<'_>) -> Value {
    php_array![
        "person" => *person,
        "assigned" => format(round(*hours)),
        "capacity" => format(*capacity),
        "remaining" => format(round(capacity - hours)),
        "utilization" => percent(share(*hours, *capacity).or(Some(0.0))),
        "over" => hours > capacity,
    ]
    .into()
}

/// The budget of a project in `withBudgets($rows, $budgets)`.
fn budget_row(budget: &Forecast) -> Value {
    php_array![
        "open" => format(budget.open),
        "planned_all" => format(budget.planned),
        "rate" => format(budget.rate),
        "exhaustion" => budget.exhaustion.as_deref().unwrap_or(NOTHING),
        "risk" => budget.risk,
        "risk_label" => budget.risk_label.as_str(),
        "over" => budget.planned > budget.open,
    ]
    .into()
}

fn parameters(
    services: &Services,
    week: &Week,
    view: &str,
    texts: &Texts,
) -> Result<PhpArray, Thrown> {
    let dates = Dates::of(&week.user);
    let forecaster = Forecaster {
        database: &services.database,
        texts,
        dates: &dates,
        today: &week::today(&week.user)?,
        monday: &week.monday,
    };
    let projects = week.totals(|row| &row.project);
    let ids: Vec<_> = projects.iter().map(|(row, _)| row.project_id).collect();
    let budgets = forecaster.projects(&ids)?;
    let projects = projects.iter().map(|(row, hours)| {
        let budget = budgets.iter().find(|budget| budget.id == row.project_id);
        let budget = budget.map_or(Value::Null, budget_row);
        Value::from(php_array![
            "label" => row.project.as_str(),
            "customer" => row.customer.as_str(),
            "hours" => format(round(*hours)),
            "budget" => budget,
        ])
    });
    let customers = week.totals(|row| &row.customer);
    let customers = customers.iter().map(|(row, hours)| {
        let hours = format(round(*hours));
        Value::from(php_array!["label" => row.customer.as_str(), "hours" => hours])
    });
    let people = week.people();
    let page = PageSetup::new("weekly_planning.title.assignments").with_actions(ASSIGNMENTS);
    Ok(php_array![
        "page_setup" => page.value(),
        "scope" => week.scope.value(texts)?,
        "week" => week.monday.format(DAY),
        "week_label" => dates.week(&week.monday)?,
        "prev_week" => modify(&week.monday, "-7 days")?.format(DAY),
        "next_week" => modify(&week.monday, "+7 days")?.format(DAY),
        "status" => week.state,
        "views" => views(&VIEWS),
        "view" => view,
        "detail" => PhpArray::list(week.details.iter().map(Detail::value)),
        "summary" => week.summary(&people),
        "by_person" => PhpArray::list(people.iter().map(person_row)),
        "by_customer" => PhpArray::list(customers),
        "by_project" => PhpArray::list(projects),
    ])
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let week = Week::of(services, request)?;
    let view = selected_view(request, &VIEWS)?;
    let parameters = parameters(services, &week, view, &Texts::of(request));
    render(
        services,
        request,
        "@WeeklyPlanning/assignments.html.twig",
        parameters.map_err(throwable)?,
    )
}

/// `export($request)`: a file with commas.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let week = Week::of(services, request)?;
    let name = format!("weekly_assignments_{}.csv", week.monday.format(DAY));
    let rows = week.details.into_iter().map(|row| {
        vec![
            row.person,
            row.customer,
            row.project,
            plain(row.hours),
            plain(row.capacity),
            row.notes,
        ]
    });
    csv(&name, &CSV_TITLES, rows, &Texts::of(request))
}
