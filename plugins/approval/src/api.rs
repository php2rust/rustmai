//! `API/`: the weeks and the overtime of a user.

use std::sync::Arc;

use kimai_rs::api::{response, response_with};
use kimai_rs::controller::{Body, action, locale, signed_in};
use kimai_rs::date_time_factory::{in_utc, modify};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;

use crate::approval::{Approval, submit};
use crate::lockdown;
use crate::mail::Mails;
use crate::people::{self, Scope};
use crate::settings::{MAIL_SUBMITTED, Settings};
use crate::status::NOT_SUBMITTED;
use crate::week::Weeks;
use crate::work::{DAY, date, durations_of_year};

/// The classes with their method.
const CLASSES: [(&str, &str, Body); 5] = [
    (
        "KimaiPlugin\\ApprovalBundle\\API\\ApprovalBundleApiController",
        "submitWeekAction",
        submit_week,
    ),
    (
        "KimaiPlugin\\ApprovalBundle\\API\\ApprovalNextWeekApiController",
        "nextWeekAction",
        next_week,
    ),
    (
        "KimaiPlugin\\ApprovalBundle\\API\\ApprovalOvertimeController",
        "overtimeForYearUntil",
        overtime_of_year,
    ),
    (
        "KimaiPlugin\\ApprovalBundle\\API\\ApprovalOvertimeWeeklyController",
        "weeklyOvertime",
        weekly_overtime,
    ),
    (
        "KimaiPlugin\\ApprovalBundle\\API\\ApprovalStatusApiController",
        "submitWeekAction",
        week_status,
    ),
];

pub(crate) fn classes(services: &Arc<Services>) -> impl Iterator<Item = Class> {
    CLASSES.into_iter().map(|(class, name, body)| {
        Class::new(class).with_method(action(services, class, name, vec![], body))
    })
}

/// What each request needs.
struct Call<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    settings: Settings,
}

impl<'a> Call<'a> {
    fn new(services: &'a Services, request: &'a RequestHandle) -> Result<Self, Throwable> {
        Ok(Self {
            services,
            request,
            settings: Settings::load(&services.database).map_err(throwable)?,
        })
    }

    fn weeks(&self) -> Weeks<'_> {
        let database = &self.services.database;
        Weeks::new(database, &self.settings, locale(self.request))
    }

    fn parameter(&self, name: &str) -> Result<Option<String>, Throwable> {
        let value = self
            .request
            .with(|request| request.query().get(name, Value::Null));
        Ok(text(&value.map_err(throwable)?))
    }

    /// The day of the address. The original fails if it is not a date.
    fn day(&self) -> Result<DateTimeImmutable, Throwable> {
        let day = self.parameter("date")?;
        date(day.as_deref().unwrap_or("now")).map_err(|_| {
            let message = HttpArgs::message("The date is not valid.");
            throwable(HttpException::bad_request(message))
        })
    }

    /// `getSelectedDate($request)`: the first day of the week.
    fn monday(&self) -> Result<DateTimeImmutable, Throwable> {
        let day = self.day()?;
        if day.format("N") == "1" {
            return Ok(day);
        }
        modify(&day, "previous Monday").map_err(throwable)
    }

    fn message(&self, text: &str, status: i64) -> Result<Response, Throwable> {
        let text = self.weeks().translated(text).map_err(throwable)?;
        response_with(&text.into(), status)
    }

    /// The user of the address, or the signed-in user. A refusal is the
    /// answer of the request.
    fn user(&self) -> Result<Result<User, Response>, Throwable> {
        let current = signed_in(self.services)?;
        let Some(id) = self.parameter("user")? else {
            return Ok(Ok(current));
        };
        let id = to_int(&id.into());
        match Scope::of(self.services)? {
            Scope::Own => return self.message("api.accessDenied", 400).map(Err),
            Scope::Teams if !people::shares_team(self.services, current.id(), id)? => {
                return self.message("api.wrongTeam", 400).map(Err);
            }
            Scope::Teams | Scope::All => {}
        }
        let user = people::find(self.services, id).map_err(throwable)?;
        let user = user.as_ref().map(User::from_entity).transpose();
        match user.map_err(throwable)?.filter(User::is_enabled) {
            Some(user) => Ok(Ok(user)),
            None => self.message("api.wrongUser", 404).map(Err),
        }
    }
}

/// `ApprovalBundleApiController::submitWeekAction()`.
fn submit_week(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let call = Call::new(services, request)?;
    let first = call.monday()?.format(DAY);
    let user = match call.user()? {
        Ok(user) => user,
        Err(refusal) => return Ok(refusal),
    };
    let weeks = call.weeks();
    let next = weeks.next(&user).map_err(throwable)?;
    if next.is_some_and(|next| next < first) {
        return call.message("api.add_to_approve_previous_weeks", 400);
    }
    let database = &services.database;
    let known = Approval::newest(database, user.id(), &first).map_err(throwable)?;
    let status = known.map(|known| known.status(database)).transpose();
    let status = status.map_err(throwable)?.flatten();
    if status.is_some_and(|status| status != NOT_SUBMITTED) {
        return call.message("api.alreadyExists", 400);
    }
    let Some(approval) = submit(services, &first, &user).map_err(throwable)? else {
        return call.message("api.alreadyExists", 400);
    };
    if call.settings.is_on(MAIL_SUBMITTED, true) {
        let mails = Mails {
            services,
            weeks: &weeks,
            locale: &locale(request),
        };
        mails.submitted(&approval).map_err(throwable)?;
    }
    lockdown::update(services, &weeks, user.id()).map_err(throwable)?;
    let parameters = php_array!["user" => user.id(), "date" => first];
    let url = services.router.generate(
        crate::ROUTE.as_bytes(),
        parameters,
        ReferenceType::AbsoluteUrl,
    );
    response(&Value::String(url.map_err(throwable)?))
}

/// `nextWeekAction()`.
fn next_week(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let call = Call::new(services, request)?;
    let user = match call.user()? {
        Ok(user) => user,
        Err(refusal) => return Ok(refusal),
    };
    match call.weeks().next(&user).map_err(throwable)? {
        Some(next) => response(&next.into()),
        None => call.message("api.noData", 404),
    }
}

/// `overtimeForYearUntil()`.
fn overtime_of_year(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let call = Call::new(services, request)?;
    let day = call.day()?;
    if !call.settings.shows_overtime() {
        return call.message("api.noOvertimeSetting", 200);
    }
    let user = match call.user()? {
        Ok(user) => user,
        Err(refusal) => return Ok(refusal),
    };
    let durations = durations_of_year(&services.database, &user, &day);
    match durations.map_err(throwable)? {
        Some(durations) => response(&Value::from(&durations)),
        None => call.message("api.noData", 404),
    }
}

/// `weeklyOvertime()`.
fn weekly_overtime(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let call = Call::new(services, request)?;
    let day = call.day()?;
    if !call.settings.shows_overtime() {
        return call.message("api.noOvertimeSetting", 200);
    }
    let user = match call.user()? {
        Ok(user) => user,
        Err(refusal) => return Ok(refusal),
    };
    let begin = text(&in_utc(&day).map_err(throwable)?);
    let entries = call.weeks().with_overtime(&user, begin.as_deref());
    let entries = entries.map_err(throwable)?;
    if entries.is_empty() {
        return call.message("api.noData", 404);
    }
    let mut rows = PhpArray::new();
    for (key, row) in &entries {
        let mut row = row.as_array().cloned().unwrap_or_default();
        if row.contains_key(&Key::from("week")) {
            // The serializer writes an object without a class as `{}`.
            row.insert("week", StdClass::object(PhpArray::new()));
        }
        rows.insert(key.clone(), row.into());
    }
    response(&rows.into())
}

/// `ApprovalStatusApiController::submitWeekAction()`.
fn week_status(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let call = Call::new(services, request)?;
    let first = call.monday()?.format(DAY);
    let user = match call.user()? {
        Ok(user) => user,
        Err(refusal) => return Ok(refusal),
    };
    let database = &services.database;
    let approval = Approval::newest(database, user.id(), &first).map_err(throwable)?;
    let status = approval
        .map(|approval| approval.status(database))
        .transpose();
    let status = status.map_err(throwable)?.flatten();
    call.message(status.as_deref().unwrap_or(NOT_SUBMITTED), 200)
}
