//! `Controller/HappinessReportController.php`,
//! `Reporting/HappinessReportQuery.php` and
//! `Repository/HappinessReportRepository.php`: the records of a period by user
//! and activity.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, sent_form};
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, start_of_month};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::repository::list;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::{Timesheet, elements};
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::REPORTING;
use crate::form::REPORT_FORM;

const CLASS: &str = "KimaiPlugin\\HappinessBundle\\Controller\\HappinessReportController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "__invoke", vec![], show))
}

/// The sums of some records.
#[derive(Default)]
struct Totals {
    duration: i64,
    rate: f64,
    internal_rate: f64,
    records: i64,
}

impl Totals {
    fn add(&mut self, record: &Timesheet) -> Result<(), Thrown> {
        self.duration += record.duration()?.unwrap_or_default();
        self.rate += record.rate()?;
        self.internal_rate += record.internal_rate()?.unwrap_or_default();
        self.records += 1;
        Ok(())
    }

    /// The values of the template.
    fn values(&self) -> PhpArray {
        php_array![
            "duration" => self.duration,
            "rate" => self.rate,
            "internalRate" => self.internal_rate,
            "totalRecords" => self.records,
        ]
    }
}

/// The records of a user for an activity.
struct Work {
    id: i64,
    activity: Object,
    totals: Totals,
    records: Vec<Value>,
}

/// The records of a user.
struct Person {
    id: i64,
    user: Object,
    totals: Totals,
    work: Vec<Work>,
}

/// The place of an entry with an id. If there is none, the list gets one.
fn place<T>(
    entries: &mut Vec<T>,
    is_wanted: impl Fn(&T) -> bool,
    new: impl FnOnce() -> T,
) -> &mut T {
    let index = entries.iter().position(is_wanted).unwrap_or(entries.len());
    if index == entries.len() {
        entries.push(new());
    }
    &mut entries[index]
}

impl Work {
    fn value(self) -> (Key, Value) {
        let mut values = self.totals.values();
        values.insert("activity", Value::Object(self.activity));
        values.insert("timesheets", PhpArray::list(self.records).into());
        (Key::Int(self.id), values.into())
    }
}

impl Person {
    fn add(&mut self, activity: Object, record: &Timesheet) -> Result<(), Thrown> {
        self.totals.add(record)?;
        let id = id(&activity)?;
        let work = place(
            &mut self.work,
            |work| work.id == id,
            || Work {
                id,
                activity,
                totals: Totals::default(),
                records: Vec::new(),
            },
        );
        work.totals.add(record)?;
        work.records.push(record.value());
        Ok(())
    }

    fn value(self) -> (Key, Value) {
        let mut values = self.totals.values();
        values.insert("user", Value::Object(self.user));
        let work: PhpArray = self.work.into_iter().map(Work::value).collect();
        values.insert("activities", work.into());
        (Key::Int(self.id), values.into())
    }
}

/// The records that the form selects, the newest one first.
fn records(database: &RequestDatabase, values: &Values) -> Result<Vec<Timesheet>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    builder
        .select(["t", "u", "a", "p", "c"].map(Value::from).into())?
        .from(TIMESHEET, "t", None)?
        .join("t.user", "u", None, None, None)?
        .join("t.activity", "a", None, None, None)?
        .left_join("t.project", "p", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .add_order_by("t.begin", Some("DESC".into()))?;
    let range = DateRange::of(&values.get("dateRange")).unwrap_or_default();
    if let Some(begin) = range.begin {
        builder
            .and_where(vec![expr.gte("t.begin", ":begin").into()])?
            .set_parameter("begin", DateTime::object(begin), None);
    }
    if let Some(end) = range.end {
        builder
            .and_where(vec![expr.lte("t.begin", ":end").into()])?
            .set_parameter("end", DateTime::object(end), None);
    }
    for (name, column) in [
        ("users", "t.user"),
        ("activities", "t.activity"),
        ("projects", "t.project"),
        ("customers", "p.customer"),
    ] {
        let ids: Result<Vec<_>, _> = elements(&values.get(name))?.iter().map(id).collect();
        let ids = ids?;
        if !ids.is_empty() {
            builder
                .and_where(vec![expr.r#in(column, format!(":{name}"))?.into()])?
                .set_parameter(name, list(&ids), None);
        }
    }
    let records = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    let records = records.as_array().into_iter().flat_map(PhpArray::values);
    Ok(records.filter_map(Timesheet::of).collect())
}

/// `getGroupedByUserAndActivity($query)`.
fn data(database: &RequestDatabase, values: &Values) -> Result<PhpArray, Thrown> {
    let mut people: Vec<Person> = Vec::new();
    let mut totals = Totals::default();
    for record in records(database, values)? {
        let (Some(user), Some(activity)) = (record.user()?, record.activity()?) else {
            continue;
        };
        let id = id(&user)?;
        let person = place(
            &mut people,
            |person| person.id == id,
            || Person {
                id,
                user,
                totals: Totals::default(),
                work: Vec::new(),
            },
        );
        person.add(activity, &record)?;
        totals.add(&record)?;
    }
    let users: PhpArray = people.into_iter().map(Person::value).collect();
    Ok(php_array![
        "users" => users,
        "totals" => totals.values(),
    ])
}

/// The first values of the form: this month.
fn first_values(user: &User) -> Result<Values, Thrown> {
    let now = DateTimeFactory::for_user(user)?.date("now")?;
    let range = DateRange {
        begin: Some(start_of_month(&now)?),
        end: Some(end_of_month(&now)?),
    };
    Ok(Values::of(php_array![
        "dateRange" => Value::new_object(range),
        "customers" => PhpArray::new(),
        "projects" => PhpArray::new(),
        "activities" => PhpArray::new(),
        "users" => PhpArray::new(),
    ]))
}

/// `__invoke($request, $reportRepository)`. A wrong value in the form does not
/// change the report.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, REPORTING)?;
    let user = signed_in(services)?;
    let values = first_values(&user).map_err(throwable)?;
    let form = sent_form(services, request, REPORT_FORM, &values, PhpArray::new())?;
    let data = data(&services.database, &values).map_err(throwable)?;
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "report_title" => "report_happiness",
        "form" => view_object(&view),
        "reportData" => data,
    ];
    let template = "@Happiness/reporting/happiness.html.twig";
    render(services, request, template, parameters)
}
