//! `Service/TimeReportService.php`: the records of a period.

use kimai_rs::date_time_factory::{end_of_month, start_of_day, start_of_month};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::repository::query::{Order, State, TimesheetQuery, Viewer};
use kimai_rs::repository::timesheet::find_all;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

pub(crate) const DAY: &str = "Y-m-d";
/// The last day is before the first one.
pub(crate) const ORDER: &str = "The end date must not be before the start date.";
/// The names of the sums in seconds.
const SUMS: [&str; 4] = ["entries", "duration", "billable", "notExported"];

/// Some days, both ends included.
pub(crate) struct Days {
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: DateTimeImmutable,
}

impl Days {
    /// `dayRange($begin, $end)`: nothing if the last day is before the first.
    pub(crate) fn new(
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
    ) -> Result<Option<Self>, Thrown> {
        let begin = start_of_day(begin)?;
        let end = end.set_time(23, 59, 59, 0);
        let end = end.map_err(|error| thrown(&error))?;
        Ok((begin <= end).then_some(Self { begin, end }))
    }

    /// `monthRange($month)`.
    pub(crate) fn month(day: &DateTimeImmutable) -> Result<Self, Thrown> {
        let end = end_of_month(day)?.set_time(23, 59, 59, 0);
        Ok(Self {
            begin: start_of_month(day)?,
            end: end.map_err(|error| thrown(&error))?,
        })
    }

    /// `isFullMonth($begin, $end)`.
    pub(crate) fn is_month(&self) -> Result<bool, Thrown> {
        let month = Self::month(&self.begin)?;
        Ok(month.texts(DAY) == self.texts(DAY))
    }

    pub(crate) fn texts(&self, format: &str) -> [String; 2] {
        [&self.begin, &self.end].map(|day| day.format(format))
    }
}

/// A limit for the records of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Only {
    Billable,
    NotExported,
}

/// Which records a report has.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Choice([Option<Only>; 2]);

impl Choice {
    /// The limits, and if the report has each of them.
    pub(crate) fn new(limits: [(Only, bool); 2]) -> Self {
        Self(limits.map(|(only, is_on)| is_on.then_some(only)))
    }

    pub(crate) fn has(self, only: Only) -> bool {
        self.0.contains(&Some(only))
    }
}

/// `summarizePeriod(…)` and `groupByCustomer($rows)`: the customers with their
/// projects, as the template reads them.
pub(crate) fn summary(
    database: &RequestDatabase,
    days: &Days,
    choice: Choice,
) -> Result<Vec<PhpArray>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![
            "c.id AS customerId, c.name AS customerName".into(),
            "p.id AS projectId, p.name AS projectName".into(),
            "COUNT(t.id) AS entries, SUM(t.duration) AS duration".into(),
            "SUM(CASE WHEN t.billable = true THEN t.duration ELSE 0 END) AS billable".into(),
            "SUM(CASE WHEN t.exported = false THEN t.duration ELSE 0 END) AS notExported".into(),
        ])?
        .from(TIMESHEET, "t", None)?
        .join("t.project", "p", None, None, None)?
        .join("p.customer", "c", None, None, None)?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .and_where(vec![expr.gte("t.begin", ":begin").into()])?
        .and_where(vec![expr.lte("t.begin", ":end").into()])?
        .set_parameter("begin", DateTime::object(days.begin.clone()), None)
        .set_parameter("end", DateTime::object(days.end.clone()), None)
        .group_by(&["c.id", "c.name", "p.id", "p.name"])?
        .order_by("c.name", Some("ASC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?;
    if choice.has(Only::Billable) {
        builder.and_where(vec!["t.billable = true".into()])?;
    }
    if choice.has(Only::NotExported) {
        builder.and_where(vec!["t.exported = false".into()])?;
    }
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let mut customers: Vec<Customer> = Vec::new();
    for row in rows.filter_map(Value::as_array) {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let id = to_int(&field("customerId"));
        let sums = SUMS.map(|name| to_int(&field(name)));
        let place = customers.iter().position(|customer| customer.id == id);
        let place = place.unwrap_or_else(|| {
            customers.push(Customer {
                id,
                name: text(&field("customerName")).unwrap_or_default(),
                sums: [0; 4],
                projects: Vec::new(),
            });
            customers.len() - 1
        });
        if let Some(customer) = customers.get_mut(place) {
            for (sum, more) in customer.sums.iter_mut().zip(sums) {
                *sum += more;
            }
            let name = text(&field("projectName")).unwrap_or_default();
            let project = view(to_int(&field("projectId")), &name, sums);
            customer.projects.push(project);
        }
    }
    Ok(customers.into_iter().map(Customer::view).collect())
}

/// A customer with its projects.
struct Customer {
    id: i64,
    name: String,
    sums: [i64; 4],
    projects: Vec<PhpArray>,
}

impl Customer {
    fn view(self) -> PhpArray {
        let mut view = view(self.id, &self.name, self.sums);
        let projects = self.projects.into_iter().map(Value::from);
        view.insert("projects", PhpArray::list(projects).into());
        view
    }
}

fn view(id: i64, name: &str, sums: [i64; 4]) -> PhpArray {
    let mut view = php_array!["id" => id, "name" => name];
    for (name, sum) in SUMS.into_iter().zip(sums) {
        view.insert(name, sum.into());
    }
    view
}

/// `find($filter, $currentUser)`: the records of a project that the viewer
/// can see, the first one first.
pub(crate) fn find(
    database: &RequestDatabase,
    viewer: Viewer,
    [customer, project]: [i64; 2],
    days: &Days,
    choice: Choice,
) -> Result<Vec<Object>, Thrown> {
    let mut query = TimesheetQuery::new(Some(viewer));
    query.customers = vec![customer];
    query.projects = vec![project];
    query.begin = Some(days.begin.clone());
    query.end = Some(days.end.clone());
    query.state = Some(State::Stopped);
    query.base.order_by = "begin".into();
    query.base.order = Order::Ascending;
    query.is_billable = choice.has(Only::Billable).then_some(true);
    query.is_exported = choice.has(Only::NotExported).then_some(false);
    find_all(database, &query)
}

/// `totalDuration($entries)`.
pub(crate) fn total(entries: &[Object]) -> Result<i64, Thrown> {
    let mut total = 0;
    for entry in entries {
        let record = Timesheet::of(&Value::Object(entry.clone()));
        let duration = record.map(|record| record.duration()).transpose()?;
        total += duration.flatten().unwrap_or_default();
    }
    Ok(total)
}
