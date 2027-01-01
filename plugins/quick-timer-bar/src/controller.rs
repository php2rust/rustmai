//! `TimerBarController.php`, `QuickCreateController.php` and
//! `AssetController.php`.

use std::sync::Arc;

use inline_edit::choices::Choices;
use inline_edit::quick_creator::{Failure, QuickCreator};
use inline_edit::{assets, trim};
use kimai_rs::controller::form_page::flash_error;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, locale, number_of, redirect_to, redirect_to_route,
    signed_in,
};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entry::{Writer, running};
use crate::input::{self, Input, sent, sent_number};
use crate::{FILES, PERMISSION, times, version, view};

const BAR: &str = "KimaiPlugin\\QuickTimerBarBundle\\Controller\\TimerBarController";
const CREATE: &str = "KimaiPlugin\\QuickTimerBarBundle\\Controller\\QuickCreateController";
const ASSET: &str = "KimaiPlugin\\QuickTimerBarBundle\\Controller\\AssetController";
/// The name of the token and of the translations.
const TOKEN: &str = "timer_bar";
const FLASHES: &str = "flashmessages";
const FOUND: i64 = 302;
const NOT_FOUND: i64 = 404;
const UNPROCESSABLE: i64 = 422;

const TIMES_NOT_ALLOWED: &str = "timer_bar.times_not_allowed";
const INVALID_SELECTION: &str = "timer_bar.invalid_selection";
const INVALID_TIME: &str = "timer_bar.invalid_time";
const UPDATE_ERROR: &str = "action.update.error";
const START_ERROR: &str = "timesheet.start.error";

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let bar = |name, body: Body| action(services, BAR, name, vec![], body);
    let create = |name, body: Body| action(services, CREATE, name, vec![], body);
    let name = Parameter::new("name").typed("string");
    vec![
        Class::new(BAR)
            .with_method(bar("start", start))
            .with_method(bar("update", update))
            .with_method(bar("finish", finish))
            .with_method(bar("continueEntry", continue_entry))
            .with_method(bar("describeEntry", describe_entry))
            .with_method(bar("status", status))
            .with_method(bar("stop", stop)),
        Class::new(CREATE)
            .with_method(create("project", create_project))
            .with_method(create("activity", create_activity)),
        Class::new(ASSET).with_method(action(services, ASSET, "asset", vec![name], asset)),
    ]
}

fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

fn translated(request: &RequestHandle, key: &str, domain: &str) -> Result<String, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(Some(key.as_bytes()), &PhpArray::new(), Some(domain), None);
    let text = text.map_err(throwable)?;
    Ok(text.to_string_lossy().into_owned())
}

/// `isTokenValid($request)`.
fn has_token(services: &Services, request: &RequestHandle) -> Result<bool, Throwable> {
    let token = CsrfToken::new(TOKEN, Some(&sent(request, "_token")?));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    is_valid.map_err(throwable)
}

/// `SAME_SITE_PATH`: an address of this server.
fn is_own_path(path: &str) -> bool {
    let is_wrong = |byte: u8| byte <= b' ' || byte == 0x7f || byte == b'\\';
    path.starts_with('/') && !path.starts_with("//") && !path.bytes().any(is_wrong)
}

/// `redirectBack($request)`.
fn back(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let target = sent(request, "_target_path")?;
    if is_own_path(&target) {
        return redirect_to(target, FOUND);
    }
    redirect_to_route(services, request, "timesheet")
}

/// The begin and the end that the user wrote.
type Period = (Option<DateTimeImmutable>, Option<DateTimeImmutable>);

/// What the actions for records need.
struct Page<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    user: &'a User,
    writer: Writer<'a>,
    mode: TrackingMode,
}

impl<'a> Page<'a> {
    fn new(
        services: &'a Services,
        request: &'a RequestHandle,
        user: &'a User,
    ) -> Result<Self, Throwable> {
        Ok(Self {
            services,
            request,
            user,
            writer: Writer::new(services, request, user)?,
            mode: TrackingMode::active(&services.configuration).map_err(throwable)?,
        })
    }

    /// `flashError($error)` and `redirectBack($request)`.
    fn refuse(&self, error: &str) -> Result<Response, Throwable> {
        flash_error(self.request, "", error)?;
        back(self.services, self.request)
    }

    /// The values of the record, if the token is correct.
    fn input(&self) -> Result<Option<Input>, Throwable> {
        if !has_token(self.services, self.request)? {
            return Ok(None);
        }
        self.read()
    }

    fn read(&self) -> Result<Option<Input>, Throwable> {
        let choices = Choices {
            database: &self.services.database,
            viewer: self.services.viewer(self.user)?,
        };
        input::read(self.request, &choices)
    }

    /// `findRunningEntry($request, $permission)`.
    fn running(&self, permission: &str) -> Result<Option<Timesheet>, Throwable> {
        let id = sent_number(self.request, "timesheet")?;
        self.writer.running(id, permission)
    }

    /// `flashFailure()` and `redirectBack($request)`.
    fn finish(&self, result: Result<(), Failure>) -> Result<Response, Throwable> {
        if let Err(failure) = result {
            let reason = failure.message(|key| Ok(key.to_owned()))?;
            flash_error(self.request, &reason, UPDATE_ERROR)?;
        }
        back(self.services, self.request)
    }

    /// `getEnteredPeriod($request, $user)`: nothing for a wrong time. An end
    /// before the begin is on the next day.
    fn period(&self) -> Result<Option<Period>, Throwable> {
        let (begin, end) = (
            sent(self.request, "begin_time")?,
            sent(self.request, "end_time")?,
        );
        let (begin, end) = (trim(&begin), trim(&end));
        if begin.is_empty() && end.is_empty() {
            return Ok(Some((None, None)));
        }
        let date = sent(self.request, "date")?;
        let read = || {
            let Some(day) = times::parse_day(&date, &view::zone_of(self.user)?)? else {
                return Ok(None);
            };
            let Some(begin_time) = times::parse(begin, &day)? else {
                return Ok(None);
            };
            if end.is_empty() {
                return Ok(Some((Some(begin_time), None)));
            }
            let Some(mut end_time) = times::parse(end, &day)? else {
                return Ok(None);
            };
            if end_time <= begin_time {
                end_time = modify(&end_time, "+1 day")?;
            }
            Ok(Some((Some(begin_time), Some(end_time))))
        };
        read().map_err(|error: Thrown| throwable(error))
    }

    /// `getRunningBegin()`: a time that is still to come is one of yesterday.
    fn running_begin(
        &self,
        record: &Timesheet,
        time: &str,
        date: &str,
    ) -> Result<Option<DateTimeImmutable>, Thrown> {
        let zone = view::zone_of(self.user)?;
        let day = if date.is_empty() {
            None
        } else {
            times::parse_day(date, &zone)?
        };
        let day = match (day, record.begin()?) {
            (Some(day), _) => day,
            (None, None) => times::today(&zone)?,
            (None, Some(begin)) => {
                kimai_rs::date_time_factory::start_of_day(&begin.set_timezone(&zone))?
            }
        };
        let begin = times::parse(time, &day)?;
        let is_later = |begin: &DateTimeImmutable| *begin > DateTimeImmutable::now();
        match begin {
            Some(begin) if is_later(&begin) => modify(&begin, "-1 day").map(Some),
            begin => Ok(begin),
        }
    }

    /// `saveRunningChanges()`: the text of an error, or nothing.
    fn save(&self, record: &Timesheet) -> Result<Option<String>, Throwable> {
        let error = |key: &str| Ok(Some(key.to_owned()));
        let Some(input) = self.read()? else {
            return error(INVALID_SELECTION);
        };
        let time = sent(self.request, "begin_time")?;
        let mut begin = None;
        if !trim(&time).is_empty() {
            if !self.mode.can_edit_begin() {
                return error(TIMES_NOT_ALLOWED);
            }
            let date = sent(self.request, "date")?;
            begin = self
                .running_begin(record, &time, &date)
                .map_err(throwable)?;
            if begin.is_none() {
                return error(INVALID_TIME);
            }
        }
        match self.writer.update(record, &input, begin.as_ref(), None) {
            Ok(()) => Ok(None),
            Err(failure) => failure.message(|key| Ok(key.to_owned())).map(Some),
        }
    }
}

/// `start($request)`: starts a record, or adds one that has ended.
fn start(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let page = Page::new(services, request, &user)?;
    let Some(input) = page.input()? else {
        return page.refuse(INVALID_SELECTION);
    };
    let Some((begin, end)) = page.period()? else {
        return page.refuse(INVALID_TIME);
    };
    let is_allowed = (begin.is_none() || page.mode.can_edit_begin())
        && (end.is_none() || page.mode.can_edit_end());
    if !is_allowed {
        return page.refuse(TIMES_NOT_ALLOWED);
    }
    page.finish(page.writer.add(&input, begin.as_ref(), end.as_ref()))
}

/// `update($request)`: saves the changes of the record that runs.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let page = Page::new(services, request, &user)?;
    let record = page.running("edit")?;
    let is_valid = record.is_some() && has_token(services, request)?;
    let Some(record) = record.filter(|_| is_valid) else {
        return respond_to_update(&page, Err(INVALID_SELECTION));
    };
    match page.save(&record)? {
        Some(error) => respond_to_update(&page, Err(&error)),
        None => respond_to_update(&page, Ok(&record)),
    }
}

/// `respondToUpdate()`: the script gets JSON, and a form another page.
fn respond_to_update(
    page: &Page<'_>,
    result: Result<&Timesheet, &str>,
) -> Result<Response, Throwable> {
    let format = page
        .request
        .with_mut(|request| request.get_preferred_format(Some("html")));
    let format = format.map_err(throwable)?;
    let is_script = format.is_some_and(|format| format.to_string_lossy() == "json");
    match result {
        Ok(record) if is_script => {
            let begin = record.begin().map_err(throwable)?;
            let begin = begin.map(|begin| begin.format(view::ATOM));
            json(php_array!["begin" => begin.unwrap_or_default()], 200)
        }
        Ok(_) => back(page.services, page.request),
        Err(error) if is_script => {
            let message = translated(page.request, error, FLASHES)?;
            json(php_array!["message" => message], UNPROCESSABLE)
        }
        Err(error) => {
            flash_update_error(page.request, error)?;
            back(page.services, page.request)
        }
    }
}

/// `flashUpdateError($error)`.
fn flash_update_error(request: &RequestHandle, error: &str) -> Result<(), Throwable> {
    let reason = translated(request, error, FLASHES)?;
    flash_error(request, &reason, UPDATE_ERROR)
}

/// `finish($request)`: gives the record that runs an end.
fn finish(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let page = Page::new(services, request, &user)?;
    let record = page.running("edit")?;
    let input = match record {
        Some(_) => page.input()?,
        None => None,
    };
    let (Some(record), Some(input)) = (record, input) else {
        return page.refuse(INVALID_SELECTION);
    };
    if !page.mode.can_edit_begin() || !page.mode.can_edit_end() {
        return page.refuse(TIMES_NOT_ALLOWED);
    }
    let Some((Some(begin), Some(end))) = page.period()? else {
        return page.refuse(INVALID_TIME);
    };
    page.finish(
        page.writer
            .update(&record, &input, Some(&begin), Some(&end)),
    )
}

/// `continueEntry($request)`: starts a record with the work of an old one.
fn continue_entry(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let page = Page::new(services, request, &user)?;
    let source = page.writer.find(sent_number(request, "timesheet")?);
    let source = source.map_err(throwable)?;
    let is_valid = source.is_some() && has_token(services, request)?;
    let Some(source) = source.filter(|_| is_valid) else {
        return page.refuse(START_ERROR);
    };
    page.finish(page.writer.restart(&source))
}

/// `describeEntry($request)`.
fn describe_entry(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let user = signed_in(services)?;
    let id = request.with(|request| number_of(request.query(), "timesheet"))?;
    let record = Writer::new(services, request, &user)?.find(id);
    let Some(record) = record.map_err(throwable)? else {
        let message = translated(request, START_ERROR, FLASHES)?;
        return json(php_array!["message" => message], NOT_FOUND);
    };
    let entry = view::entry(&record, &user, &locale(request));
    json(entry.map_err(throwable)?, 200)
}

/// `status()`: the record that runs.
fn status(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let find = || {
        let running = running(services.database.manager()?, &user)?;
        running.first().map_or(Ok(None), Timesheet::id)
    };
    let id = find().map_err(throwable)?;
    json(php_array!["running" => id.unwrap_or_default()], 200)
}

/// `stop($request)`: saves the changes that the form also has, and stops the
/// record.
fn stop(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let page = Page::new(services, request, &user)?;
    let record = page.running("stop")?;
    let is_valid = record.is_some() && has_token(services, request)?;
    let Some(record) = record.filter(|_| is_valid) else {
        return page.refuse("timesheet.stop.error");
    };
    let has_changes = request.with(|request| request.request().has("project"));
    if has_changes
        && services.is_granted_on("edit", &record.value())?
        && let Some(error) = page.save(&record)?
    {
        flash_update_error(request, &error)?;
        return back(services, request);
    }
    page.finish(page.writer.stop(&record))
}

/// `respond($request, $create)`.
fn respond(
    services: &Arc<Services>,
    request: &RequestHandle,
    create: impl Fn(&QuickCreator<'_>) -> Result<PhpArray, Failure>,
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let user = signed_in(services)?;
    let created = if has_token(services, request)? {
        create(&QuickCreator::new(services, request, &user)?)
    } else {
        Err(Failure::Refused("quick_create.failed"))
    };
    match created {
        Ok(data) => json(data, 200),
        Err(failure) => {
            let message = failure.message(|key| translated(request, key, TOKEN))?;
            json(php_array!["message" => message], UNPROCESSABLE)
        }
    }
}

/// `project($request)`.
fn create_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    respond(services, request, |creator| {
        let (name, customer) = (sent(request, "name")?, sent(request, "customer")?);
        let project = creator.create_project(&name, &customer)?;
        let customer = related(&project, "customer")?;
        let customer = customer.map(|customer| read_text(&customer, "name"));
        let mut values = php_array![
            "id" => Value::Null,
            "name" => Value::Null,
            "customer" => customer.transpose()?.unwrap_or_default(),
        ];
        for (name, value) in &view::project(&project)? {
            values.insert(name.clone(), value.clone());
        }
        Ok(values)
    })
}

/// `activity($request)`.
fn create_activity(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    respond(services, request, |creator| {
        let project = creator.choices.project(sent_number(request, "project")?)?;
        let activity = creator.create_activity(&sent(request, "name")?, project)?;
        Ok(view::activity(&activity)?)
    })
}

/// `asset($request, $name)`.
fn asset(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    assets::answer(request, FILES, arguments.get(1), version())
}
