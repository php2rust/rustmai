//! `Service/RetainerBookingService.php`: writes the record for the planning of
//! a month in each project that has the box.

use std::sync::Arc;

use kimai_rs::command::environment::Environment;
use kimai_rs::doctrine::entity::{id, read, read_text, related};
use kimai_rs::doctrine::mapping::{ACTIVITY, USER};
use kimai_rs::error::throwable;
use kimai_rs::project::is_visible_at;
use kimai_rs::repository::find_by_ids;
use kimai_rs::security::FIREWALL;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::timesheet::service::Error;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateError, DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::query::context::{HYDRATE_OBJECT, HYDRATE_SCALAR};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::authentication::token::username_password_token::UsernamePasswordToken;
use symfony_security_core::user::user_interface::UserInterface as _;

use crate::balance::{marked, objects};
use crate::fields::PLANNING;
use crate::month::to_seconds;
use crate::settings::Settings;

/// The hour at which each record begins.
const HOUR: i64 = 9;

/// What happened to a project.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Booked,
    Skipped,
    Failed,
}

impl Status {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Booked => "booked",
            Self::Skipped => "skipped",
            Self::Failed => "error",
        }
    }
}

/// A row of the table of the command.
pub(crate) struct Row {
    pub(crate) project: String,
    pub(crate) status: Status,
    pub(crate) message: String,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn exception(error: DateError) -> Thrown {
    thrown(&error)
}

fn refused(message: impl Into<String>) -> Throwable {
    throwable(Thrown::new("RuntimeException", message.into(), 0))
}

/// The records of one month.
struct Booking<'a> {
    environment: &'a Environment,
    settings: Settings<'a>,
    owner: Object,
    user: User,
    begin: DateTimeImmutable,
}

impl Booking<'_> {
    /// `findActivity($project, $id)`: the activity, if the user can select it
    /// for the project.
    fn activity(&self, project: &Object) -> Result<Option<Object>, Thrown> {
        let manager = self.environment.services.database.manager()?;
        let found = find_by_ids(manager, ACTIVITY, &[self.settings.activity()], &[])?;
        let Some(activity) = found.into_iter().next() else {
            return Ok(None);
        };
        let is_usable = match related(&activity, "project")? {
            Some(owner) => id(&owner)? == id(project)?,
            None => read(project, "globalActivities")?.is_truthy(),
        };
        let is_visible = read(&activity, "visible")?.is_truthy();
        Ok((is_visible && is_usable).then_some(activity))
    }

    /// `alreadyBooked(…)`.
    fn is_booked(&self, project: &Object, activity: &Object) -> Result<bool, Thrown> {
        let manager = self.environment.services.database.manager()?;
        let query = manager.create_query(include_str!("booked.dql"));
        query.set_parameter("user", self.user.id(), None);
        query.set_parameter("project", id(project)?, None);
        query.set_parameter("activity", id(activity)?, None);
        query.set_parameter("description", self.settings.description(), None);
        for (name, [hour, minute, second]) in [("from", [0, 0, 0]), ("until", [23, 59, 59])] {
            let time = self.begin.set_time(hour, minute, second, 0);
            query.set_parameter(name, DateTime::object(time.map_err(exception)?), None);
        }
        let rows = run_now(query.get_result(HYDRATE_SCALAR))?;
        let row = rows.as_array().and_then(|rows| rows.values().next());
        let count = row.and_then(Value::as_array);
        Ok(count.and_then(|row| row.values().next()).map_or(0, to_int) > 0)
    }

    fn save(&self, project: &Object, activity: &Object) -> Result<(), Error> {
        let seconds = to_seconds(self.settings.hours());
        let record = Timesheet::new(&self.owner)?;
        record.set_project(project)?;
        record.set_activity(activity)?;
        record.set_begin(&self.begin)?;
        let end = self.begin.get_timestamp() + seconds;
        record.set_end(Some(&self.begin.set_timestamp(end)))?;
        record.set_duration(Some(seconds))?;
        record.set_description(Some(&self.settings.description()))?;
        record.set_billable_mode(BillableMode::Automatic)?;
        let services = &self.environment.services;
        let service = services.timesheet_service(&self.environment.request, &self.user);
        let service = service.map_err(|error| Error::Other(kimai_rs::mail::exception(&error)))?;
        service.save(&record)
    }

    /// `bookProject(…)`.
    fn book(&self, project: &Object, is_dry: bool) -> Result<Row, Thrown> {
        let row = |status, message: String| {
            Ok(Row {
                project: read_text(project, "name")?,
                status,
                message,
            })
        };
        if !is_visible_at(project, &self.begin)? {
            let message = "Project is not active at the booking date";
            return row(Status::Skipped, message.to_owned());
        }
        let Some(activity) = self.activity(project)? else {
            let id = self.settings.activity();
            let message = format!("Activity {id} not found or not usable on this project");
            return row(Status::Skipped, message);
        };
        if self.is_booked(project, &activity)? {
            return row(Status::Skipped, "Already booked".to_owned());
        }
        if is_dry {
            return row(Status::Booked, "Would book (dry run)".to_owned());
        }
        match self.save(project, &activity) {
            Ok(()) => row(Status::Booked, "Booked".to_owned()),
            Err(error) => row(Status::Failed, error.message()),
        }
    }
}

/// The user who books, if the account is enabled.
fn owner(environment: &Environment, name: &str) -> Result<Option<Object>, Thrown> {
    let repository = environment
        .services
        .database
        .manager()?
        .get_repository(USER)?;
    let mut builder = repository.create_query_builder("u", None)?;
    builder
        .r#where(vec![Value::from("u.username = :username")])?
        .or_where(vec!["u.email = :username".into()])?
        .set_parameter("username", name, None);
    let users = run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))?;
    let Some(user) = objects(&users).into_iter().next() else {
        return Ok(None);
    };
    Ok(read(&user, "enabled")?.is_truthy().then_some(user))
}

/// The begin of the records: the day of the settings in a month.
fn begin(user: &User, month: &DateTimeImmutable, day: i64) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(exception)?;
    let part = |format: &str| month.format(format).parse().unwrap_or_default();
    let now = DateTimeImmutable::now().set_timezone(&zone);
    let day = now.set_date(part("Y"), part("n"), day).map_err(exception)?;
    day.set_time(HOUR, 0, 0, 0).map_err(exception)
}

/// `book($month, $dryRun)`.
pub(crate) fn book(
    environment: &Environment,
    month: &DateTimeImmutable,
    is_dry: bool,
) -> Result<Vec<Row>, Throwable> {
    let settings = Settings(&environment.services.configuration);
    let name = settings.user_name();
    let owner = owner(environment, &name).map_err(throwable)?;
    let owner =
        owner.ok_or_else(|| refused(format!("Retainer user \"{name}\" not found or disabled.")))?;
    if settings.activity() == 0 {
        return Err(refused("No retainer activity ID configured."));
    }
    let user = User::from_entity(&owner).map_err(throwable)?;
    // The rights of this user count.
    let token = UsernamePasswordToken::new(Arc::new(user.clone()) as _, FIREWALL, user.get_roles());
    let token = Arc::new(token.map_err(throwable)?);
    let tokens = &environment.services.token_storage;
    tokens.set_token(Some(token as _)).map_err(throwable)?;

    let run = || {
        let mut projects = Vec::new();
        for project in marked(&environment.services.database, PLANNING)? {
            projects.push((id(&project)?, project));
        }
        projects.sort_by_key(|(id, _)| *id);
        let booking = Booking {
            environment,
            settings,
            begin: begin(&user, month, settings.day_of_month())?,
            owner,
            user,
        };
        let rows = projects.iter();
        let rows = rows.map(|(_, project)| booking.book(project, is_dry));
        rows.collect::<Result<_, _>>()
    };
    run().map_err(throwable)
}
