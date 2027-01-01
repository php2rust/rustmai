//! `Controller/GoogleCalendarController.php`.

use std::fmt::Write as _;
use std::sync::Arc;

use kimai_rs::controller::form_page::{UPDATE_SUCCESS, flash_error, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, locale, redirect_to, redirect_to_route,
    render, signed_in, url,
};
use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::entity::read_text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::hash::hash_equals;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;
use symfony_security_csrf::csrf_token::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::account::{self, PRIMARY, disconnect, is_connected};
use crate::client::{Client, Refusal, Stop, authorization_url, is_configured, is_on, text_of};
use crate::form::{CALENDARS, SETTINGS_FORM};
use crate::import::{Import, Item};
use crate::link;
use crate::target::Targets;

const CLASS: &str = "KimaiPlugin\\GoogleCalendarBundle\\Controller\\GoogleCalendarController";
pub(crate) const PERMISSION: &str = "create_own_timesheet";
pub(crate) const ROUTE: &str = "google_calendar";
const REVIEW: &str = "google_calendar_review";
const CALLBACK: &str = "google_calendar_callback";
/// The places in the session for a connection that goes on.
const SESSION_STATE: &str = "google_calendar_oauth_state";
const SESSION_LOCALE: &str = "google_calendar_oauth_locale";
const STATE_LENGTH: i64 = 16;
const LONGEST_PERIOD: i64 = 62;
const FLASHES: Option<&str> = Some("flashmessages");
const FAILED: &str = "gcal.connect_failed";
const DAY: &str = "Y-m-d";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let actions: [(_, Body); 5] = [
        ("indexAction", index),
        ("connectAction", connect),
        ("callbackAction", callback),
        ("disconnectAction", disconnect_account),
        ("reviewAction", review),
    ];
    let mut class = Class::new(CLASS);
    for (name, body) in actions {
        let run = move |services: &Arc<Services>, request: &RequestHandle, values: &[Value]| {
            deny_access_unless_granted(services, PERMISSION)?;
            body(services, request, values)
        };
        class = class.with_method(action(services, CLASS, name, vec![], run));
    }
    class
}

/// A text of the messages at the top of a page.
fn message(request: &RequestHandle, key: &str, values: &PhpArray) -> Result<String, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(Some(key.as_bytes()), values, FLASHES, None);
    Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
}

/// Shows why Google refused.
fn show(request: &RequestHandle, refusal: &Refusal) -> Result<(), Throwable> {
    let reason = message(request, refusal.key, &refusal.values)?;
    flash_error(request, &reason, FAILED)
}

/// A value of the query.
fn query_text(request: &RequestHandle, name: &str, default: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.query().get_string(name, default));
    Ok(value.map_err(throwable)?.to_string_lossy().into_owned())
}

/// `isCsrfTokenValid($name, $token)`; a wrong token gives a message.
fn check_token(
    services: &Services,
    request: &RequestHandle,
    name: &str,
) -> Result<bool, Throwable> {
    let token = request.with(|request| request.request().get_string("_token", ""));
    let token = token.map_err(throwable)?;
    let token = CsrfToken::new(name, Some(&token.to_string_lossy()));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    let is_valid = is_valid.map_err(throwable)?;
    if !is_valid {
        flash(request, "error", "action.csrf.error")?;
    }
    Ok(is_valid)
}

/// `redirectToRoute($route, $parameters)`.
fn redirect(services: &Services, route: &str, parameters: PhpArray) -> Result<Response, Throwable> {
    let page = url(services, route, parameters)?;
    redirect_to(page.to_php_string().unwrap_or_default(), 302)
}

/// `getRedirectUri()`: Google wants one address, so it has no language.
fn redirect_uri(services: &Services) -> Result<String, Throwable> {
    let reference = ReferenceType::AbsoluteUrl;
    let router = &services.router;
    let address = router.generate(CALLBACK.as_bytes(), PhpArray::new(), reference);
    Ok(address.map_err(throwable)?.to_string_lossy().into_owned())
}

/// `getOrCreate($user)`.
fn account_of(services: &Services, user: &User) -> Result<Object, Throwable> {
    if let Some(account) = account::find(&services.database, user.id()).map_err(throwable)? {
        return Ok(account);
    }
    let owner = load(&services.database, user).map_err(throwable)?;
    let owner = owner.ok_or_else(|| {
        let message = HttpArgs::message("The user does not exist.");
        throwable(HttpException::not_found(message))
    })?;
    account::new(owner).map_err(throwable)
}

/// The period of the page: at first this week until today.
struct Period {
    from: DateTimeImmutable,
    to: DateTimeImmutable,
    /// Why the period is not valid.
    error: Option<String>,
}

impl Period {
    /// `getPeriod($request)`.
    fn read(request: &RequestHandle, user: &User) -> Result<Self, Throwable> {
        let failed = |error: Thrown| throwable(error);
        let zone = DateTimeZone::new(user.timezone());
        let zone = zone.map_err(|error| failed(thrown(&error)))?;
        let today = DateTimeImmutable::new("today", Some(&zone));
        let today = today.map_err(|error| failed(thrown(&error)))?;
        let sent = |name| {
            let text = query_text(request, name, "")?;
            let date = DateTimeImmutable::create_from_format("!Y-m-d", &text, Some(&zone));
            Ok::<_, Throwable>(date.ok())
        };
        let from = match sent("from")? {
            Some(from) => from,
            None => modify(&today, "monday this week").map_err(failed)?,
        };
        let to = sent("to")?.unwrap_or(today);
        let day = |date: &DateTimeImmutable| utc_date(&date.format(DAY)).map_err(failed);
        let days = day(&from)?.diff(&day(&to)?);
        let days = days.map_err(|error| failed(thrown(&error)))?.days;
        let error = if to < from {
            Some(message(
                request,
                "gcal.error_period_reversed",
                &PhpArray::new(),
            )?)
        } else if days >= LONGEST_PERIOD {
            let values = php_array!["%days%" => LONGEST_PERIOD.to_string()];
            Some(message(request, "gcal.error_period_too_long", &values)?)
        } else {
            None
        };
        Ok(Self { from, to, error })
    }

    fn query(&self) -> PhpArray {
        php_array!["from" => self.from.format(DAY), "to" => self.to.format(DAY)]
    }

    /// The period for the templates.
    fn value(&self) -> PhpArray {
        php_array![
            "from" => DateTime::object(self.from.clone()),
            "to" => DateTime::object(self.to.clone()),
            "query" => self.query(),
        ]
    }
}

/// `getCalendarChoices($account)`: the names and the ids of the calendars.
/// The account is not connected any more if Google refuses it.
fn calendars(
    services: &Services,
    request: &RequestHandle,
    account: &Object,
) -> Result<PhpArray, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let translated = |key: &str, values: &PhpArray| {
        let text = translator.trans(Some(key.as_bytes()), values, None, None);
        text.map(|text| text.to_string_lossy().into_owned())
    };
    let list = Client::new(services, account).calendars();
    if let Err(Stop::Google(refusal)) = &list {
        if refusal.loses_access {
            disconnect(account).map_err(throwable)?;
        }
        show(request, refusal)?;
    }
    // The account can have a new token, or none.
    account::save(&services.database, account).map_err(throwable)?;
    let list = match list {
        Ok(list) => list,
        Err(Stop::Google(_)) => Vec::new(),
        Err(Stop::Other(error)) => return Err(throwable(error)),
    };

    let mut choices = PhpArray::new();
    let mut ids = Vec::new();
    for calendar in &list {
        let id = text_of(calendar, "id").unwrap_or_default();
        let name = text_of(calendar, "summaryOverride").or_else(|| text_of(calendar, "summary"));
        let name = name.unwrap_or_else(|| id.clone());
        let (name, id) = if is_on(calendar, "primary") {
            let name = translated("gcal.primary_calendar", &php_array!["%name%" => name]);
            (name.map_err(throwable)?, PRIMARY.to_owned())
        } else {
            (name, id)
        };
        choices.insert(name.as_str(), id.as_str().into());
        ids.push(id);
    }
    if !ids.iter().any(|id| id == PRIMARY) {
        let name = translated("gcal.primary_calendar_fallback", &PhpArray::new());
        choices.insert(name.map_err(throwable)?.as_str(), PRIMARY.into());
        ids.push(PRIMARY.to_owned());
    }
    let own = read_text(account, "calendarId").map_err(throwable)?;
    if !ids.contains(&own) {
        choices.insert(own.as_str(), own.as_str().into());
    }
    Ok(choices)
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let database = &services.database;
    let known = account::find(database, user.id()).map_err(throwable)?;
    let account = match &known {
        Some(account) => account.clone(),
        None => account_of(services, &user)?,
    };
    let is_active = || is_connected(&account).map_err(throwable);
    let choices = if is_active()? {
        calendars(services, request, &account)?
    } else {
        PhpArray::new()
    };
    let view = if is_active()? {
        let options = php_array![
            CALENDARS => choices,
            "action" => url(services, ROUTE, PhpArray::new())?,
        ];
        let factory = services.form_factory(request, &user)?;
        let form = factory.create(SETTINGS_FORM, Value::Object(account.clone()), options);
        let form = form.map_err(throwable)?;
        if is_sent(request, &form)? {
            account::save(database, &account).map_err(throwable)?;
            flash(request, "success", UPDATE_SUCCESS)?;
            return redirect_to_route(services, request, ROUTE);
        }
        view_object(&form.create_view(None).map_err(throwable)?)
    } else {
        Value::Null
    };
    let links = known.map(|account| link::latest(database, &account));
    let links = links.transpose().map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("Google Calendar").value(),
        "account" => Value::Object(account),
        "form" => view,
        "configured" => is_configured(services),
        "redirect_uri" => redirect_uri(services)?,
        "links" => links.unwrap_or_default(),
        "period" => Period::read(request, &user)?.value(),
    ];
    let page = "@GoogleCalendar/index.html.twig";
    render(services, request, page, parameters)
}

/// `connectAction()`: sends the user to Google.
fn connect(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if !is_configured(services) {
        flash(request, "error", "gcal.not_configured")?;
        return redirect_to_route(services, request, ROUTE);
    }
    let bytes = random_bytes(STATE_LENGTH).map_err(throwable)?;
    let state = bytes.iter().fold(String::new(), |mut state, byte| {
        // A `String` takes each text.
        let _ = write!(state, "{byte:02x}");
        state
    });
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    for (name, value) in [
        (SESSION_STATE, state.clone()),
        (SESSION_LOCALE, locale(request)),
    ] {
        session.set(name, value.into()).map_err(throwable)?;
    }
    let address = authorization_url(services, &redirect_uri(services)?, &state);
    redirect_to(address, 302)
}

/// `callbackAction()`: the user comes back from Google.
fn callback(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let mut kept = [SESSION_STATE, SESSION_LOCALE].into_iter().map(|name| {
        let value = session.get(name, Value::Null).map_err(throwable)?;
        session.remove(name).map_err(throwable)?;
        Ok::<_, Throwable>(value.to_php_string().filter(|_| !value.is_null()))
    });
    let (state, language) = (kept.next().transpose()?, kept.next().transpose()?);
    let state = state.flatten();
    let language = language.flatten();
    let language = language.unwrap_or_else(|| request.with(Request::get_default_locale));
    // The address of this page has no language.
    request.with_mut(|request| request.set_locale(language.clone()));

    let sent = query_text(request, "state", "")?;
    let code = query_text(request, "code", "")?;
    if !state.is_some_and(|state| hash_equals(state.as_bytes(), sent.as_bytes())) {
        let reason = message(request, "gcal.error_invalid_state", &PhpArray::new())?;
        flash_error(request, &reason, FAILED)?;
    } else if code.is_empty() {
        // The user can say no.
        let error = php_array!["%error%" => query_text(request, "error", "-")?];
        let reason = message(request, "gcal.error_not_authorized", &error)?;
        flash_error(request, &reason, FAILED)?;
    } else {
        let account = account_of(services, &signed_in(services)?)?;
        let client = Client::new(services, &account);
        match client.authorize(&code, &redirect_uri(services)?) {
            Ok(()) => {
                account::save(&services.database, &account).map_err(throwable)?;
                flash(request, "success", "gcal.connected")?;
            }
            Err(Stop::Google(refusal)) => show(request, &refusal)?,
            Err(Stop::Other(error)) => return Err(throwable(error)),
        }
    }
    redirect(services, ROUTE, php_array!["_locale" => language])
}

/// `disconnectAction()`.
fn disconnect_account(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if check_token(services, request, "google_calendar_disconnect")? {
        let user = signed_in(services)?;
        let database = &services.database;
        if let Some(account) = account::find(database, user.id()).map_err(throwable)? {
            Client::new(services, &account)
                .revoke()
                .and_then(|()| disconnect(&account))
                .and_then(|()| account::save(database, &account))
                .map_err(throwable)?;
        }
        flash(request, "success", "gcal.disconnected")?;
    }
    redirect_to_route(services, request, ROUTE)
}

/// `reviewAction()`: the rows of a period, and the records for them.
fn review(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let account = account::find(&services.database, user.id()).map_err(throwable)?;
    let account = match account {
        Some(account) if is_connected(&account).map_err(throwable)? => account,
        _ => return redirect_to_route(services, request, ROUTE),
    };
    let period = Period::read(request, &user)?;
    if let Some(error) = &period.error {
        flash_error(request, error, "gcal.invalid_period")?;
        return redirect_to_route(services, request, ROUTE);
    }
    let targets = Targets::load(&services.database, &services.viewer(&user)?);
    let targets = targets.map_err(throwable)?;
    let import = Import::new(services, request, &user, &account, &targets)?;
    let until = modify(&period.to, "+1 day").map_err(throwable)?;
    let mut items = match import.load(&period.from, &until) {
        Ok(items) => items,
        Err(Stop::Google(refusal)) => {
            show(request, &refusal)?;
            return redirect_to_route(services, request, ROUTE);
        }
        Err(Stop::Other(error)) => return Err(throwable(error)),
    };

    let is_post = request.with_mut(|request| request.is_method("POST"));
    if is_post.map_err(throwable)? {
        if !check_token(services, request, REVIEW)? {
            return redirect(services, REVIEW, period.query());
        }
        let rows = request.with(|request| request.request().all_of("rows"));
        import
            .apply(&mut items, &rows.map_err(throwable)?)
            .map_err(throwable)?;
        let created = import.register(&mut items).map_err(throwable)?;
        if items.iter().all(|item| item.error.is_none()) {
            if created > 0 {
                flash(request, "success", "gcal.registered")?;
            }
            return redirect(services, REVIEW, period.query());
        }
        flash(request, "warning", "gcal.registered_with_errors")?;
    }
    let list = |entities: Vec<Object>| PhpArray::list(entities.into_iter().map(Value::Object));
    let parameters = php_array![
        "page_setup" => PageSetup::new("Google Calendar").value(),
        "items" => PhpArray::list(items.iter().map(Item::value)),
        "period" => period.value(),
        "projects" => list(targets.projects),
        "activities" => list(targets.activities),
    ];
    let page = "@GoogleCalendar/review.html.twig";
    render(services, request, page, parameters)
}
