//! `Controller/TimeEditorController.php`: the page with the records of a
//! person. It only reads, because the page sends each change to the API.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, number_of, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::{id, id_of, read, read_text, related};
use kimai_rs::error::throwable;
use kimai_rs::repository::query::{Order, TimesheetQuery};
use kimai_rs::repository::timesheet::find_all;
use kimai_rs::repository::{choices, objects};
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::period::Period;

const CLASS: &str = "KimaiPlugin\\WsTimesheetBundle\\Controller\\TimeEditorController";
pub(crate) const ROUTE: &str = "ws_time_editor";
/// The user needs both rights.
pub(crate) const PERMISSIONS: [&str; 2] = ["quick-entry", "view_other_timesheet"];
const DATE: &str = "Y-m-d";
const TIME: &str = "Y-m-d\\TH:i";
const OK: i64 = 200;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "reload", vec![], reload))
}

/// The name of an entity that can be missing.
fn name_of(entity: Option<&Object>) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| read(entity, "name"))
}

fn id_or_null(entity: Option<&Object>) -> Result<Value, Thrown> {
    let id = entity.map(id_of).transpose()?.flatten();
    Ok(id.map_or(Value::Null, Value::Int))
}

/// The people whose records the page can show, and the selected one.
struct Editor<'a> {
    services: &'a Services,
    viewer: User,
    people: PhpArray,
    selected: Object,
    person: User,
    period: Period,
    today: DateTimeImmutable,
}

impl<'a> Editor<'a> {
    fn new(services: &'a Services, request: &RequestHandle) -> Result<Self, Throwable> {
        for permission in PERMISSIONS {
            deny_access_unless_granted(services, permission)?;
        }
        let viewer = signed_in(services)?;
        let (wanted, view, date) = request.with(|request| {
            let query = request.query();
            Ok::<_, Throwable>((
                number_of(query, "user")?,
                query.get_string("view", "").map_err(throwable)?,
                query.get_string("date", "").map_err(throwable)?,
            ))
        })?;
        let wanted = if wanted == 0 { viewer.id() } else { wanted };

        // The records of people who left are still in the reports.
        let manager = services.database.manager().map_err(throwable)?;
        let found = choices::all_users(manager, &services.viewer(&viewer)?);
        let found = found.and_then(|users| objects(&users)).map_err(throwable)?;
        let mut people = PhpArray::new();
        let mut selected = None;
        for user in found {
            let id = id(&user).map_err(throwable)?;
            if id == wanted {
                selected = Some(user.clone());
            }
            people.insert(id, Value::Object(user));
        }
        let selected = selected.ok_or_else(|| {
            let unknown = HttpArgs::message("Unknown user");
            HttpException::not_found(unknown).throwable()
        })?;
        let read_period = || {
            let person = User::from_entity(&selected)?;
            let dates = DateTimeFactory::for_user(&person)?;
            let today = dates.date("today")?;
            let zone: DateTimeZone = today.get_timezone();
            let period = Period::new(
                &dates,
                &zone,
                &view.to_string_lossy(),
                &date.to_string_lossy(),
            )?;
            Ok::<_, Thrown>((person, period, today))
        };
        let (person, period, today) = read_period().map_err(throwable)?;
        Ok(Self {
            services,
            viewer,
            people,
            selected,
            person,
            period,
            today,
        })
    }

    fn is_own(&self) -> bool {
        self.person.id() == self.viewer.id()
    }

    /// `canCreate($user)`: the API needs the right for own records also for
    /// those of another person.
    fn can_create(&self) -> Result<bool, Throwable> {
        let is_granted = |permission| self.services.is_granted(permission);
        Ok(is_granted("create_own_timesheet")?
            && (self.is_own() || is_granted("create_other_timesheet")?))
    }

    /// `entries($user, $period)`.
    fn entries(&self) -> Result<PhpArray, Throwable> {
        let mut query = TimesheetQuery {
            user: Some(self.person.id()),
            begin: Some(self.period.begin.clone()),
            end: Some(self.period.end.clone()),
            ..TimesheetQuery::new(None)
        };
        query.base.order = Order::Ascending;
        let records = find_all(&self.services.database, &query).map_err(throwable)?;
        let mut entries = Vec::new();
        for record in records {
            let record = Timesheet::from_object(record);
            if self.services.is_granted_on("view", &record.value())? {
                entries.push(self.entry(&record)?.into());
            }
        }
        Ok(PhpArray::list(entries))
    }

    /// `toArray($entry)`.
    fn entry(&self, record: &Timesheet) -> Result<PhpArray, Throwable> {
        let read = || {
            let time = |time: Option<DateTimeImmutable>| {
                time.map_or(Value::Null, |time| time.format(TIME).into())
            };
            let (project, activity) = (record.project()?, record.activity()?);
            let duration = if record.is_running()? {
                None
            } else {
                record.duration()?
            };
            Ok::<_, Thrown>(php_array![
                "id" => record.id()?.map_or(Value::Null, Value::Int),
                "begin" => time(record.begin()?),
                "end" => time(record.end()?),
                "duration" => duration.unwrap_or_default(),
                "project" => id_or_null(project.as_ref())?,
                "projectName" => name_of(project.as_ref())?,
                "customerName" => name_of(record.customer()?.as_ref())?,
                "activity" => id_or_null(activity.as_ref())?,
                "activityName" => name_of(activity.as_ref())?,
                "description" => record.description()?,
                "billable" => record.is_billable()?,
            ])
        };
        let mut entry = read().map_err(throwable)?;
        for (name, permission) in [
            ("canEdit", "edit"),
            ("canDelete", "delete"),
            ("canBill", "edit_billable"),
        ] {
            let is_granted = self.services.is_granted_on(permission, &record.value())?;
            entry.insert(name, is_granted.into());
        }
        Ok(entry)
    }

    /// `projects($repository)` and `activities($repository, $projectIds)`: the
    /// page selects by the day of each record, because a project can end
    /// within a month.
    fn work(&self) -> Result<(PhpArray, PhpArray), Throwable> {
        let viewer = self.services.viewer(&self.viewer)?;
        let database = &self.services.database;
        let read_work = || {
            let projects = choices::projects(database.manager()?, &viewer, &[], &[], None, None);
            let projects = objects(&projects?)?;
            let ids = projects.iter().map(id).collect::<Result<Vec<_>, _>>()?;
            let projects = projects.iter().map(project_row);
            let projects = projects.collect::<Result<Vec<_>, _>>()?;
            let activities = choices::activities_of(database, &viewer, &[], &ids)?;
            let activities = objects(&activities)?;
            let activities = activities.iter().map(activity_row);
            let activities = activities.collect::<Result<Vec<_>, _>>()?;
            Ok::<_, Thrown>((PhpArray::list(projects), PhpArray::list(activities)))
        };
        read_work().map_err(throwable)
    }
}

fn project_row(project: &Object) -> Result<Value, Thrown> {
    let customer = related(project, "customer")?;
    let day = |property| {
        let day = date_of(&read(project, property)?);
        Ok::<_, Thrown>(day.map_or(Value::Null, |day| day.format(DATE).into()))
    };
    let is_customer_billable = customer
        .as_ref()
        .map_or(Ok(Value::Null), |customer| read(customer, "billable"))?;
    let is_billable = read(project, "billable")?.is_truthy()
        && (is_customer_billable.is_null() || is_customer_billable.is_truthy());
    let customer = customer.map(|customer| read_text(&customer, "name"));
    Ok(Value::from(php_array![
        "id" => id(project)?,
        "name" => read(project, "name")?,
        "customer" => customer.transpose()?.unwrap_or_default(),
        "start" => day("start")?,
        "end" => day("end")?,
        "globals" => read(project, "globalActivities")?.is_truthy(),
        "billable" => is_billable,
    ]))
}

fn activity_row(activity: &Object) -> Result<Value, Thrown> {
    Ok(Value::from(php_array![
        "id" => id(activity)?,
        "name" => read(activity, "name")?,
        "project" => id_or_null(related(activity, "project")?.as_ref())?,
        "billable" => read(activity, "billable")?.is_truthy(),
    ]))
}

/// `index($request, $projects, $activities)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let editor = Editor::new(services, request)?;
    let billable = if editor.is_own() {
        "edit_billable_own_timesheet"
    } else {
        "edit_billable_other_timesheet"
    };
    let (projects, activities) = editor.work()?;
    let page = PageSetup::new("time_editor.title").with_domain("ws_timesheet");
    let parameters = php_array![
        "page_setup" => page.value(),
        "people" => editor.people.clone(),
        "selected" => Value::Object(editor.selected.clone()),
        "period" => editor.period.value().map_err(throwable)?,
        "today" => editor.today.format(DATE),
        "can_create" => editor.can_create()?,
        "can_bill" => services.is_granted(billable)?,
        "entries" => editor.entries()?,
        "projects" => projects,
        "activities" => activities,
    ];
    let template = "@WsTimesheet/time_editor/index.html.twig";
    render(services, request, template, parameters)
}

/// `reload($request)`: the records again, after the page stored a change.
fn reload(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let entries = Editor::new(services, request)?.entries()?;
    JsonResponse::new(entries.into(), OK, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}
