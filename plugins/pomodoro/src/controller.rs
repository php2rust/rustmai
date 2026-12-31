//! `FocusController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, deny_access_unless_granted_on, render, signed_in, url,
};
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::doctrine::mapping::{TIMESHEET, USER};
use kimai_rs::error::throwable;
use kimai_rs::repository::timesheet::active_entries;
use kimai_rs::services::Services;
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::timesheet::service::{self, TimesheetService};
use kimai_rs::user::User;
use kimai_rs::user::entity::set_preference;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::LockMode;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::CsrfToken;

use crate::form::{BREAK, DEFAULT_URL, FOCUS, Kind, MINUTES};
use crate::minutes;
use crate::repository::{Destination, available_activity, available_project, break_destination};
use crate::session::Timer;

const CLASS: &str = "KimaiPlugin\\PomodoroBundle\\FocusController";
pub(crate) const ROUTE: &str = "pomodoro_focus";
pub(crate) const PERMISSION: &str = "start_own_timesheet";
/// The setting of a user with the ids of the last record, its project and its
/// activity.
const LAST_FOCUS: &str = "pomodoro_last_focus";
const CREATED: i64 = 201;
const CONFLICT: i64 = 409;
const UNPROCESSABLE: i64 = 422;
const NO_MINUTES: &str = "Enter a positive whole number of minutes.";
const NO_MODE: &str = "Pomodoro requires Kimai’s default or punch-in/out time-tracking mode.";
const NO_DESTINATION: &str = "The configured break project or activity is unavailable.";
const NOT_VALID: &str = "Check the focus form.";
const RUNS: &str =
    "A timesheet is already running. Stop it in Kimai before starting another timer.";
const NO_SWITCH: &str =
    "The current timer can’t be switched right now. Check your running entries and try again.";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let is_break = Parameter::new("break")
        .typed("bool")
        .with_default(false.into());
    let kind = Parameter::new("kind").typed("string");
    Class::new(CLASS)
        .with_method(action("focus", vec![is_break], focus))
        .with_method(action("saveDefaultDuration", vec![kind], save_duration))
        .with_method(action("active", vec![], active))
}

fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

fn json_error(message: &str, status: i64) -> Result<Response, Throwable> {
    json(php_array!["error" => message], status)
}

/// A field of the request that is not in a form.
fn sent(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    Ok(text(&value.map_err(throwable)?))
}

/// What each action needs.
struct Page<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    user: User,
    timer: Timer,
}

impl<'a> Page<'a> {
    fn new(services: &'a Arc<Services>, request: &'a RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        Ok(Self {
            services,
            request,
            user: signed_in(services)?,
            timer: Timer::of(request)?,
        })
    }

    fn active_entries(&self) -> Result<Vec<Timesheet>, Throwable> {
        let manager = self.services.database.manager().map_err(throwable)?;
        let records = active_entries(manager, Some(self.user.id())).map_err(throwable)?;
        Ok(records.into_iter().map(Timesheet::from_object).collect())
    }

    /// `activeState($request, $active)`.
    fn state(&self) -> Result<PhpArray, Throwable> {
        let active = self.active_entries()?;
        let ids = active.iter().map(|record| record.id().map_err(throwable));
        let ids = ids.collect::<Result<Vec<_>, _>>()?;
        let only = match active.as_slice() {
            [record] if self.services.is_granted_on("stop", &record.value())? => {
                record.id().map_err(throwable)?
            }
            _ => None,
        };
        let shown = |id: Option<i64>| id.filter(|_| id == only).map_or(Value::Null, Value::from);
        Ok(php_array![
            "activeIds" => PhpArray::list(ids.into_iter().flatten().map(Value::from)),
            "breakId" => shown(self.timer.break_id()?),
            "focusId" => shown(self.timer.completed_focus_id()?),
        ])
    }

    /// `timerForm($entry, $break)`.
    fn form(&self, record: &Timesheet, kind: &Kind) -> Result<FormRef, Throwable> {
        let stored = self.user.preference(kind.preference).unwrap_or_default();
        let minutes = minutes::parse(stored).unwrap_or(kind.minutes);
        let of_kind = php_array!["kind" => kind.name];
        let options = php_array![
            "action" => url(self.services, kind.route, PhpArray::new())?,
            "attr" => php_array!["id" => format!("{}-form", kind.name)],
            "csrf_token_id" => format!("pomodoro_{}", kind.name),
            MINUTES => minutes.to_string(),
            DEFAULT_URL => url(self.services, "pomodoro_default_duration", of_kind)?,
        ];
        let factory = self.services.form_factory(self.request, &self.user)?;
        factory
            .create_named(kind.form, kind.class, record.value(), options)
            .map_err(throwable)
    }

    fn destination(&self) -> Result<Option<Destination>, Throwable> {
        let viewer = self.services.viewer(&self.user)?;
        break_destination(&self.services.database, &viewer).map_err(throwable)
    }

    /// `prefillFocus($entry, $user)`: the work of the last time.
    fn prefill(&self, record: &Timesheet) -> Result<(), Throwable> {
        let Some(stored) = self.user.preference(LAST_FOCUS) else {
            return Ok(());
        };
        let mut ids = stored.splitn(3, ':').map(|id| to_int(&id.into()));
        let (previous, project, activity) = (ids.next(), ids.next(), ids.next());
        let services = self.services;
        let viewer = services.viewer(&self.user)?;
        let copy = || -> Result<(), Thrown> {
            let database = &services.database;
            let previous = run_now(
                database
                    .manager()?
                    .find(TIMESHEET, previous.unwrap_or_default().into()),
            )?;
            let previous = previous.map(Timesheet::from_object);
            let previous = previous.filter(|previous| self.is_own(previous).unwrap_or_default());
            if let Some(previous) = &previous {
                let description = previous.description()?;
                record.set_description(Some(&*description).filter(|text| !text.is_empty()))?;
                for tag in previous.tags()? {
                    if read(&tag, "visible")?.is_truthy() {
                        record.add_tag(&tag)?;
                    }
                }
            }
            let of_previous = |read: fn(&Timesheet) -> Result<Option<Object>, Thrown>| {
                let entity = previous.as_ref().map_or(Ok(None), read)?;
                entity
                    .map(|entity| kimai_rs::doctrine::entity::id(&entity))
                    .transpose()
            };
            let project = match project {
                Some(project) => Some(project),
                None => of_previous(Timesheet::project)?,
            };
            let Some(project) = project else {
                return Ok(());
            };
            let Some(project) = available_project(database, &viewer, project)? else {
                return Ok(());
            };
            record.set_project(&project)?;
            let activity = match activity {
                Some(activity) => Some(activity),
                None => of_previous(Timesheet::activity)?,
            };
            let activity = activity.map_or(Ok(None), |activity| {
                available_activity(database, &viewer, &project, activity)
            })?;
            activity.map_or(Ok(()), |activity| record.set_activity(&activity))
        };
        copy().map_err(throwable)
    }

    fn is_own(&self, record: &Timesheet) -> Result<bool, Thrown> {
        let user = record.user()?;
        let id = user.map(|user| kimai_rs::doctrine::entity::id(&user));
        Ok(id.transpose()? == Some(self.user.id()))
    }

    /// `savePreference($user, $name, $value)`, when nobody else changes the
    /// user.
    fn save_preference(&self, name: &str, value: &str) -> Result<(), Throwable> {
        let store = || -> Result<(), Thrown> {
            let user = load(&self.services.database, &self.user)?;
            let missing = || Thrown::new("LogicException", "The user does not exist.", 0);
            let user = user.ok_or_else(missing)?;
            set_preference(&user, name, Some(value))?;
            self.services.database.store(&user)
        };
        store().map_err(throwable)
    }

    /// `transactional()`: another request of the user waits. An error leaves
    /// no change.
    fn alone<T>(&self, change: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
        let manager = self.services.database.manager()?;
        run_now(manager.begin_transaction())?;
        let lock = LockMode::PessimisticWrite;
        let user = run_now(manager.find_with_lock(USER, self.user.id().into(), lock, None));
        let result = user.map_err(Failure::from).and_then(|_| change());
        if result.is_ok() {
            run_now(manager.commit())?;
        } else {
            run_now(manager.rollback())?;
        }
        result
    }

    /// Ends the record that runs, and gives the new one its end as the begin.
    /// Another record that runs can stay, and then nothing changes.
    fn switch(
        &self,
        service: &TimesheetService,
        record: &Timesheet,
        previous: &str,
        kind: &Kind,
    ) -> Result<bool, Failure> {
        let expected = if kind.has_work() {
            self.timer.break_id()?
        } else {
            self.timer.completed_focus_id()?
        };
        let active = self.active_entries()?;
        let [linked] = active.as_slice() else {
            return Ok(false);
        };
        let id = linked.id()?;
        if id != expected || id.is_none_or(|id| id.to_string() != previous) {
            return Ok(false);
        }
        let manager = self.services.database.manager()?;
        run_now(manager.refresh_with_lock(linked.object(), LockMode::PessimisticWrite))?;
        if !linked.is_running()? || !self.is_own(linked)? {
            return Ok(false);
        }
        deny_access_unless_granted_on(self.services, "stop", &linked.value())?;
        deny_access_unless_granted_on(self.services, "start", &record.value())?;
        service.stop(linked)?;
        // The end can be in the future, because the program rounds it.
        let Some(end) = linked.end()? else {
            return Ok(false);
        };
        let now = DateTimeImmutable::now().set_timezone(&end.get_timezone());
        let is_later = |date: &DateTimeImmutable| date.get_timestamp() > now.get_timestamp();
        if !is_later(&end) {
            record.set_begin(&end)?;
        } else if record.begin()?.is_some_and(|begin| is_later(&begin)) {
            record.set_begin(&now)?;
        }
        Ok(true)
    }

    /// The transaction of `focus()`. The answer tells if the record runs.
    fn start(
        &self,
        service: &TimesheetService,
        record: &Timesheet,
        previous: Option<&str>,
        kind: &Kind,
    ) -> Result<bool, Failure> {
        let can_start = match previous {
            Some(previous) => self.switch(service, record, previous, kind)?,
            None => self.active_entries()?.is_empty(),
        };
        if !can_start {
            return Ok(false);
        }
        service.save(record)?;
        if kind.has_work() {
            let id = |entity: Option<Object>| {
                entity.map_or(Ok(0), |entity| kimai_rs::doctrine::entity::id(&entity))
            };
            let project = id(record.project()?)?;
            let activity = id(record.activity()?)?;
            let record = record.id()?.unwrap_or_default();
            self.save_preference(LAST_FOCUS, &format!("{record}:{project}:{activity}"))?;
        }
        Ok(true)
    }
}

/// Why the timer does not start.
enum Failure {
    Service(service::Error),
    Other(Throwable),
}

impl From<service::Error> for Failure {
    fn from(error: service::Error) -> Self {
        Self::Service(error)
    }
}

impl From<Thrown> for Failure {
    fn from(error: Thrown) -> Self {
        Self::Other(throwable(error))
    }
}

impl From<Throwable> for Failure {
    fn from(error: Throwable) -> Self {
        Self::Other(error)
    }
}

/// The answer after a record that breaks a rule. Other errors have their page.
fn failure(failure: Failure) -> Result<Response, Throwable> {
    use service::Error;

    let message = match failure {
        Failure::Service(Error::Invalid(violations) | Error::CannotStop(violations)) => {
            let messages = violations.iter().map(|violation| violation.get_message());
            messages
                .map(|message| message.to_php_string().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        }
        Failure::Service(Error::Denied(message)) => {
            let message = HttpArgs::message(message);
            return Err(throwable(HttpException::access_denied(message)));
        }
        Failure::Service(Error::Other(error)) => return Err(throwable(error)),
        Failure::Other(error) => return Err(error),
    };
    json_error(&message, UNPROCESSABLE)
}

/// `focus($request, $break)`: the page, and the start of a timer.
fn focus(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let kind = if arguments.get(1).is_some_and(Value::is_truthy) {
        &BREAK
    } else {
        &FOCUS
    };
    let owner = load(&services.database, &page.user).map_err(throwable)?;
    let missing = || Thrown::new("LogicException", "The user does not exist.", 0);
    let owner = owner.ok_or_else(|| throwable(missing()))?;
    let record = Timesheet::new(&owner).map_err(throwable)?;
    let service = services.timesheet_service(request, &page.user)?;
    // The start is now: the address must not have another one.
    service
        .prepare(&record, &PhpArray::new())
        .map_err(throwable)?;
    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    let is_supported = matches!(mode, TrackingMode::Default | TrackingMode::Punch);
    let is_post = request.with_mut(|request| request.is_method("POST"));
    if is_post.map_err(throwable)? {
        if !is_supported {
            return json_error(NO_MODE, UNPROCESSABLE);
        }
        return start(&page, &service, &record, kind);
    }

    let destination = page.destination()?;
    page.prefill(&record)?;
    let view = |kind| -> Result<Value, Throwable> {
        let view = page.form(&record, kind)?.create_view(None);
        Ok(view_object(&view.map_err(throwable)?))
    };
    let form = view(kind)?;
    let parameters = php_array![
        "form" => form,
        "breakForm" => destination.map_or(Ok(Value::Null), |_| view(&BREAK))?,
        "state" => page.state()?,
        "trackingUnsupported" => !is_supported,
    ];
    render(services, request, "@Pomodoro/focus.html.twig", parameters)
}

/// The part of `focus()` for a form that the user sent.
fn start(
    page: &Page<'_>,
    service: &TimesheetService,
    record: &Timesheet,
    kind: &Kind,
) -> Result<Response, Throwable> {
    let is_break = !kind.has_work();
    let form = page.form(record, kind)?;
    if is_break {
        let Some(destination) = page.destination()? else {
            return json_error(NO_DESTINATION, UNPROCESSABLE);
        };
        let fill = || -> Result<(), Thrown> {
            record.set_project(&destination.project)?;
            record.set_activity(&destination.activity)?;
            record.set_billable(false)?;
            record.set_billable_mode(BillableMode::No)
        };
        fill().map_err(throwable)?;
    }
    record.set_end(None).map_err(throwable)?;
    if !is_sent(page.request, &form)? {
        let errors = form.get_errors(true, true).map_err(throwable)?;
        let errors = errors.iter().filter_map(|error| error.error());
        let errors: Vec<_> = errors
            .map(|error| error.get_message().to_string())
            .collect();
        let message = errors.join(" ");
        let message = if message.is_empty() || message == "0" {
            NOT_VALID
        } else {
            &message
        };
        return json_error(message, UNPROCESSABLE);
    }
    let minutes = form.get("minutes").map_err(throwable)?;
    let minutes = text(&minutes.get_data().map_err(throwable)?);
    let Some(minutes) = minutes.as_deref().and_then(minutes::parse) else {
        return json_error(NO_MINUTES, UNPROCESSABLE);
    };

    let previous = sent(page.request, if is_break { "focusId" } else { "breakId" })?;
    let result = page.alone(|| page.start(service, record, previous.as_deref(), kind));
    match result {
        Ok(true) => {}
        Ok(false) => {
            let message = if previous.is_none() { RUNS } else { NO_SWITCH };
            return json_error(message, CONFLICT);
        }
        Err(error) => return failure(error),
    }
    let id = record.id().map_err(throwable)?.unwrap_or_default();
    if is_break {
        page.timer.start_break(id)?;
    } else {
        page.timer.start_focus(id, minutes::deadline(minutes))?;
    }
    let duration = minutes * minutes::MINUTE_IN_MILLISECONDS;
    json(php_array!["id" => id, "durationMs" => duration], CREATED)
}

/// `saveDefaultDuration($request, $kind)`.
fn save_duration(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let token = sent(request, "_token")?.unwrap_or_default();
    let name = format!("pomodoro_duration_{}", page.user.id());
    let token = CsrfToken::new(&name, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        let message = HttpArgs::message("Access Denied.");
        return Err(throwable(HttpException::access_denied(message)));
    }
    let minutes = sent(request, "minutes")?.unwrap_or_default();
    let Some(minutes) = minutes::parse(&minutes) else {
        return json_error(NO_MINUTES, UNPROCESSABLE);
    };
    let kind = arguments.get(1).and_then(text).unwrap_or_default();
    let kind = if kind == BREAK.name { &BREAK } else { &FOCUS };
    let minutes = minutes.to_string();
    let stored = page.alone(|| Ok(page.save_preference(kind.preference, &minutes)?));
    if let Err(error) = stored {
        return failure(error);
    }
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(None::<Vec<u8>>, 204, headers).map_err(throwable)
}

/// `active($request)`.
fn active(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    json(Page::new(services, request)?.state()?, 200)
}
