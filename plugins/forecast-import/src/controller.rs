//! `Controller/ForecastImportController.php`: the five steps of an import.

use std::sync::Arc;

use kimai_rs::controller::form_page::{
    UPDATE_ERROR, UPDATE_SUCCESS, empty_response, flash_error, is_sent,
};
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, is_on, locale, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::doctrine::entity::{read as read_field, related, text};
use kimai_rs::error::throwable;
use kimai_rs::form::multi_update;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use planner::entity::{DAY, midnight, trim};
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::client::{Credentials, Stop};
use crate::data::{ForecastData, Summary};
use crate::form::{
    CONNECT_FORM, HAS_TOKEN, PERSON_FORM, PROJECT_FORM, TAGS, TAGS_FORM, from_target, to_target,
};
use crate::importer::{ImportResult, Importer, count, number};
use crate::mapping::{A_PROJECT, Mappings, NoteOptions, PersonRow, ProjectRow};
use crate::plan::{BLOCKING, Plan, build};
use crate::preview::by_person;
use crate::reservation::has_planner;
use crate::store;
use crate::suggester::{CONFIDENT, MINIMUM};
use crate::target::Kind;

const CLASS: &str = "KimaiPlugin\\ForecastImportBundle\\Controller\\ForecastImportController";
pub(crate) const PERMISSION: &str = "import_forecast_planner";
pub(crate) const ROUTE: &str = "forecast_import";
const PEOPLE: &str = "forecast_import_people";
const PROJECTS: &str = "forecast_import_projects";
const TENTATIVE: &str = "forecast_import_tentative";
const PREVIEW: &str = "forecast_import_preview";
/// The places in the session for messages on the next page.
const SESSION_READ: &str = "forecast_import.read";
const SESSION_IMPORTED: &str = "forecast_import.imported";
const EXPIRED: &str = "forecast_import.expired";
/// The longest tag that the table can hold.
const LONGEST_TAG: usize = 150;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let actions: [(_, &[&str], Body); 15] = [
        ("index", &[], index),
        ("people", &[], people),
        ("editPerson", &["kind", "id"], edit_person),
        ("personRow", &["kind", "id"], person_row),
        ("projectRow", &["id"], project_row),
        ("stepBar", &["active"], step_bar),
        ("projects", &[], projects),
        ("acceptSuggestions", &[], accept),
        ("editProject", &["id"], edit_project),
        ("reset", &["kind", "id"], reset),
        ("tentative", &[], tentative),
        ("preview", &[], preview),
        ("run", &[], run),
        ("clearToken", &[], clear_token),
        ("removeAll", &[], remove_all),
    ];
    let class = Class::new(CLASS);
    actions
        .into_iter()
        .fold(class, |class, (name, values, body)| {
            let values = values.iter().map(|name| Parameter::new(*name)).collect();
            let run = move |services: &Arc<Services>, request: &RequestHandle, values: &[Value]| {
                deny_access_unless_granted(services, PERMISSION)?;
                body(services, request, values)
            };
            class.with_method(action(services, CLASS, name, values, run))
        })
}

/// The data of the last request to Forecast.
fn data_of(services: &Services) -> Result<Option<ForecastData>, Throwable> {
    store::data(&services.database).map_err(stopped)
}

fn stopped(stop: Stop) -> Throwable {
    throwable(match stop {
        Stop::Refused(refusal) => Thrown::new("RuntimeException", refusal.0, 0),
        Stop::Failed(error) => error,
    })
}

fn not_found() -> Throwable {
    throwable(HttpException::not_found(HttpArgs::message("Not Found")))
}

/// A field of the form that a user sent.
fn sent(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    Ok(text(&value.map_err(throwable)?))
}

/// `isCsrfTokenValid($name, $token)`; a wrong token gives a message.
fn check_token(
    services: &Services,
    request: &RequestHandle,
    name: &str,
) -> Result<bool, Throwable> {
    let token = sent(request, "_token")?.unwrap_or_default();
    let token = CsrfToken::new(name, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    let is_valid = is_valid.map_err(throwable)?;
    if !is_valid {
        flash(request, "error", EXPIRED)?;
    }
    Ok(is_valid)
}

/// Takes a value from the session.
fn take(request: &RequestHandle, name: &str) -> Result<Value, Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    session.remove(name).map_err(throwable)
}

fn keep(request: &RequestHandle, name: &str, value: PhpArray) -> Result<(), Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    session.set(name, value.into()).map_err(throwable)
}

/// A translated text of this plugin.
fn translated(
    request: &RequestHandle,
    name: &str,
    values: &PhpArray,
    domain: Option<&str>,
) -> Result<String, Throwable> {
    let id = format!("forecast_import.{name}");
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(Some(id.as_bytes()), values, domain, None);
    Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
}

/// The message with the number of changed records.
fn flash_count(request: &RequestHandle, name: &str, count: i64) -> Result<(), Throwable> {
    let values = php_array!["%count%" => count];
    let text = translated(request, name, &values, Some("flashmessages"))?;
    flash(request, "success", &text)
}

/// Data with entities. It is an object, because the validator checks each
/// entity in an array.
fn entities(data: PhpArray) -> Value {
    StdClass::object(data)
}

fn create_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    class: &str,
    data: impl Into<Value>,
    options: PhpArray,
) -> Result<FormRef, Throwable> {
    services
        .form_factory(request, &signed_in(services)?)?
        .create(class, data.into(), options)
        .map_err(throwable)
}

fn view(form: &FormRef) -> Result<Value, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    Ok(view_object(&view))
}

/// The values of the fields of a valid form.
fn values(form: &FormRef) -> Result<PhpArray, Throwable> {
    let data = form.get_data().map_err(throwable)?;
    Ok(data
        .as_array()
        .cloned()
        .unwrap_or_else(|| multi_update::values(&data)))
}

fn show(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    parameters: PhpArray,
) -> Result<Response, Throwable> {
    let template = format!("@ForecastImport/{template}.html.twig");
    render(services, request, &template, parameters)
}

/// `capabilities()`: what the planner of this program can hold.
fn capabilities() -> PhpArray {
    php_array!["plannerInstalled" => has_planner()]
}

/// The account and the time of the stored token.
fn saved_token(services: &Services) -> Result<Value, Throwable> {
    let token = store::token(&services.database).map_err(throwable)?;
    let Some(token) = token else {
        return Ok(Value::Null);
    };
    let get = |name: &str| read_field(&token, name).map_err(throwable);
    Ok(php_array!["accountId" => get("accountId")?, "savedAt" => get("savedAt")?].into())
}

/// The stored account.
fn saved_account(services: &Services) -> Result<Option<String>, Throwable> {
    let Some(token) = store::token(&services.database).map_err(throwable)? else {
        return Ok(None);
    };
    let account = read_field(&token, "accountId");
    Ok(text(&account.map_err(throwable)?))
}

/// What a step shows below its title.
struct State {
    text: String,
    is_done: bool,
}

/// `steps($data, $active)`.
fn steps(
    services: &Services,
    request: &RequestHandle,
    data: Option<&ForecastData>,
    active: &str,
) -> Result<PhpArray, Throwable> {
    let states = match data {
        Some(data) => states(services, request, data)?.map(Some),
        None => [const { None }; 4],
    };
    let steps = [
        ("read", ROUTE, "step_connect"),
        ("people", PEOPLE, "step_people"),
        ("projects", PROJECTS, "step_projects"),
        ("tentative", TENTATIVE, "step_tentative"),
        ("preview", PREVIEW, "step_preview"),
    ];
    let steps = steps.into_iter().zip(states.into_iter().chain([None]));
    let steps = steps.map(|((key, route, title), state)| {
        let is_done = state.as_ref().is_some_and(|state| state.is_done);
        Ok::<_, Throwable>(Value::Array(php_array![
            "key" => key,
            "route" => route,
            "title" => translated(request, title, &PhpArray::new(), None)?,
            "status" => state.map_or(Value::Null, |state| state.text.into()),
            "done" => is_done,
            "active" => key == active,
            "enabled" => key == "read" || data.is_some(),
        ]))
    });
    Ok(PhpArray::list(steps.collect::<Result<Vec<_>, _>>()?))
}

/// The states of the first four steps.
fn states(
    services: &Services,
    request: &RequestHandle,
    data: &ForecastData,
) -> Result<[State; 4], Throwable> {
    let mappings = Mappings::new(&services.database);
    let people = mappings.person_rows(data).map_err(throwable)?;
    let projects = mappings.project_rows(data, false).map_err(throwable)?;
    let tags = mappings.tentative_tags().map_err(throwable)?;
    let counted = |name: &str, count: usize| {
        let values = php_array!["%count%" => number(count)];
        Ok::<_, Throwable>(State {
            text: translated(request, name, &values, None)?,
            is_done: true,
        })
    };
    let mapped = |done: usize, total: usize| {
        let values = php_array!["%done%" => number(done), "%total%" => number(total)];
        Ok::<_, Throwable>(State {
            text: translated(request, "mapped_of", &values, None)?,
            is_done: done == total,
        })
    };
    let done_people = people.iter().filter(|row| row.target.is_some()).count();
    let done_projects = projects.iter().filter(|row| row.target.is_some()).count();
    Ok([
        counted("step_read_status", data.assignments.len())?,
        mapped(done_people, people.len())?,
        mapped(done_projects, projects.len())?,
        counted("tags_chosen", tags.len())?,
    ])
}

/// The day of a field.
fn day(values: &PhpArray, name: &str) -> Result<DateTimeImmutable, Throwable> {
    let day = values.get(&name.into()).and_then(date_of);
    let day = day.ok_or_else(not_found)?;
    midnight(&day.format(DAY)).map_err(throwable)
}

/// Reads the data of Forecast with the values of the form. Gives `false` if
/// there is no token.
fn read(
    services: &Services,
    request: &RequestHandle,
    form: &FormRef,
    previous: Option<&ForecastData>,
) -> Result<bool, Stop> {
    let failed = |error: Throwable| {
        let thrown = error.downcast_ref::<Thrown>().cloned();
        let other = || Thrown::new("RuntimeException", error.to_string(), 0);
        Stop::Failed(thrown.unwrap_or_else(other))
    };
    let values = values(form).map_err(failed)?;
    let get = |name: &str| values.get(&name.into()).cloned().unwrap_or_default();
    let account = text(&get("accountId")).unwrap_or_default();
    let typed = text(&get("token")).unwrap_or_default();
    let typed = trim(&typed);
    let credentials = if typed.is_empty() {
        let saved = store::load_token(services)?;
        let Some(saved) = saved.filter(|saved| saved.account == account) else {
            let needed = translated(request, "token_needed", &PhpArray::new(), None);
            let error = FormError::message(needed.map_err(failed)?);
            let field = form.get("token");
            let result = field.and_then(|field| field.add_error(error));
            result.map_err(throwable).map_err(failed)?;
            return Ok(false);
        };
        saved
    } else {
        Credentials::new(&account, typed)?
    };
    let begin = day(&values, "begin").map_err(failed)?;
    let end = day(&values, "end").map_err(failed)?;
    let data = credentials.fetch([&begin, &end])?;
    let database = &services.database;
    store::store_data(database, &data)?;
    Mappings::new(database).save_note_options(NoteOptions {
        project: get("projectNotes").is_truthy(),
        assignment: get("assignmentNotes").is_truthy(),
    })?;
    // Only a token that Forecast accepted is stored.
    if !typed.is_empty() {
        if get("remember").is_truthy() {
            store::save_token(services, &credentials)?;
        } else {
            store::clear_token(database)?;
        }
    }
    let summary = Summary::new(&data, previous).value();
    keep(request, SESSION_READ, summary).map_err(failed)?;
    Ok(true)
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let data = data_of(services)?;
    let saved = saved_account(services)?;
    let has_token = saved.is_some();
    let account = data.as_ref().map(|data| data.account.clone()).or(saved);
    let notes = Mappings::new(&services.database).note_options();
    let notes = notes.map_err(throwable)?;
    let first = |default: &str, day: fn(&ForecastData) -> &DateTimeImmutable| {
        let day = data.as_ref().map(|data| day(data).clone());
        let day = day.map_or_else(|| midnight(default), Ok);
        day.map(DateTime::object).map_err(throwable)
    };
    let defaults = php_array![
        "projectNotes" => notes.project,
        "assignmentNotes" => notes.assignment,
        "accountId" => account.map_or(Value::Null, Value::from),
        "begin" => first("today", |data| &data.begin)?,
        "end" => first("today +12 months", |data| &data.end)?,
        "remember" => true,
    ];
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        HAS_TOKEN => has_token,
    ];
    let form = create_form(services, request, CONNECT_FORM, defaults, options)?;
    if is_sent(request, &form)? {
        match read(services, request, &form, data.as_ref()) {
            Ok(true) => return redirect_to_route(services, request, ROUTE),
            Ok(false) => {}
            Err(Stop::Refused(refusal)) => {
                flash_error(request, &refusal.0, "forecast_import.fetch_failed")?;
            }
            Err(stop) => return Err(stopped(stop)),
        }
    }
    let read = take(request, SESSION_READ)?;
    let read = Some(read).filter(|read| read.as_array().is_some() && data.is_some());
    let parameters = php_array![
        "form" => view(&form)?,
        "data" => data.as_ref().map_or(Value::Null, ForecastData::value),
        "read" => read.unwrap_or_default(),
        "steps" => steps(services, request, data.as_ref(), "read")?,
        "savedToken" => saved_token(services)?,
        "imported" => count(&services.database).map_err(throwable)?,
        "capabilities" => capabilities(),
    ];
    show(services, request, "index", parameters)
}

/// `people()`.
fn people(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    let mappings = Mappings::new(&services.database);
    let rows = mappings.person_rows(&data).map_err(throwable)?;
    let rows = rows.iter().map(|row| row.value(&mappings.reservations));
    let rows = rows.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    let parameters = php_array![
        "steps" => steps(services, request, Some(&data), "people")?,
        "data" => data.value(),
        "rows" => PhpArray::list(rows),
    ];
    show(services, request, "people", parameters)
}

/// The kind and the id of the address.
fn address_of(arguments: &[Value]) -> (String, i64) {
    let kind = arguments.get(1).and_then(text).unwrap_or_default();
    (kind, arguments.get(2).map_or(0, to_int))
}

/// The row of a person or a placeholder.
fn find_person(
    services: &Services,
    mappings: &Mappings<'_>,
    (kind, id): (&str, i64),
) -> Result<PersonRow, Throwable> {
    let data = data_of(services)?.ok_or_else(not_found)?;
    let rows = mappings.person_rows(&data).map_err(throwable)?;
    let mut rows = rows.into_iter();
    rows.find(|row| row.key() == (kind, id))
        .ok_or_else(not_found)
}

/// `saved($request, $route)`. A dialog needs no page.
fn saved(services: &Services, request: &RequestHandle, route: &str) -> Result<Response, Throwable> {
    let sender = request.with(|request| request.headers().get("X-Requested-With", None));
    if sender.is_some_and(|sender| sender == "Kimai-Modal") {
        return empty_response();
    }
    flash(request, "success", UPDATE_SUCCESS)?;
    redirect_to_route(services, request, route)
}

/// The names and the numbers at the top of the page for a target.
fn heading(
    services: &Services,
    (kind, id): (&str, i64),
    (title, subtitle): (&str, Option<&str>),
    assignments: i64,
) -> Result<PhpArray, Throwable> {
    let back = if kind == A_PROJECT { PROJECTS } else { PEOPLE };
    let reset = php_array!["kind" => kind, "id" => id];
    Ok(php_array![
        "title" => title,
        "subtitle" => subtitle.map_or(Value::Null, Value::from),
        "assignments" => assignments,
        "back" => url(services, back, PhpArray::new())?,
        "resetUrl" => url(services, "forecast_import_reset", reset)?,
    ])
}

/// `editPerson($kind, $id, $request)`.
fn edit_person(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (kind, id) = address_of(arguments);
    let mappings = Mappings::new(&services.database);
    let row = find_person(services, &mappings, (&kind, id))?;
    let address = php_array!["kind" => kind.as_str(), "id" => id];
    let address = url(services, "forecast_import_edit_person", address)?;
    let options = php_array!["action" => address];
    let data = from_target(row.target.as_ref(), Kind::User);
    let form = create_form(services, request, PERSON_FORM, entities(data), options)?;
    if is_sent(request, &form)? {
        let target = to_target(&values(&form)?);
        mappings.save(&kind, id, &target).map_err(throwable)?;
        return saved(services, request, PEOPLE);
    }
    let names = (row.name.as_str(), row.email.as_deref());
    let mut parameters = heading(services, (&kind, id), names, row.assignments)?;
    parameters.insert("form", view(&form)?);
    show(services, request, "edit", parameters)
}

/// `personRow($kind, $id)`.
fn person_row(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (kind, id) = address_of(arguments);
    let mappings = Mappings::new(&services.database);
    let row = find_person(services, &mappings, (&kind, id))?;
    let row = row.value(&mappings.reservations).map_err(throwable)?;
    show(services, request, "_person_row", php_array!["row" => row])
}

/// The row of a project.
fn find_project(
    services: &Services,
    mappings: &Mappings<'_>,
    arguments: &[Value],
) -> Result<ProjectRow, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let data = data_of(services)?.ok_or_else(not_found)?;
    let rows = mappings.project_rows(&data, true).map_err(throwable)?;
    let mut rows = rows.into_iter();
    rows.find(|row| row.id == id).ok_or_else(not_found)
}

/// `projectRow($id)`.
fn project_row(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mappings = Mappings::new(&services.database);
    let row = find_project(services, &mappings, arguments)?;
    let row = row.value(&mappings.reservations).map_err(throwable)?;
    let parameters = php_array!["row" => row, "confident" => CONFIDENT];
    show(services, request, "_project_row", parameters)
}

/// `stepBar($active)`.
fn step_bar(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let active = arguments.get(1).and_then(text).unwrap_or_default();
    let data = data_of(services)?;
    let steps = steps(services, request, data.as_ref(), &active)?;
    show(services, request, "_steps", php_array!["steps" => steps])
}

/// `projects()`.
fn projects(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    let mappings = Mappings::new(&services.database);
    let rows = mappings.project_rows(&data, true).map_err(throwable)?;
    let rows = rows.iter().map(|row| row.value(&mappings.reservations));
    let rows = rows.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    let parameters = php_array![
        "steps" => steps(services, request, Some(&data), "projects")?,
        "data" => data.value(),
        "rows" => PhpArray::list(rows),
        "confident" => CONFIDENT,
    ];
    show(services, request, "projects", parameters)
}

/// `acceptSuggestions($request)`.
fn accept(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        flash(request, "error", EXPIRED)?;
        return redirect_to_route(services, request, PROJECTS);
    };
    if check_token(services, request, "forecast_import_accept")? {
        let selected = request.with(|request| request.request().all_of("projects"));
        let selected = selected.map_err(throwable)?;
        let selected: Vec<i64> = selected.values().map(to_int).collect();
        let mappings = Mappings::new(&services.database);
        let accepted = mappings.accept(&data, Some(&selected), MINIMUM, true);
        flash_count(request, "accepted", accepted.map_err(throwable)?)?;
    }
    redirect_to_route(services, request, PROJECTS)
}

/// `editProject($id, $request)`. At first the form has the best suggestion.
fn edit_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mappings = Mappings::new(&services.database);
    let row = find_project(services, &mappings, arguments)?;
    let mut data = from_target(row.target.as_ref(), Kind::Work);
    if data.get(&"comment".into()).is_none_or(Value::is_null) {
        let comment = mappings.saved_comment(A_PROJECT, row.id);
        let comment = comment.map_err(throwable)?;
        data.insert("comment", comment.map_or(Value::Null, Value::from));
    }
    if row.target.is_none()
        && let Some(best) = row.suggestions.first()
        && let Some(project) = mappings.project(best.candidate.id).map_err(throwable)?
    {
        let customer = related(&project, "customer").map_err(throwable)?;
        data.insert("customer", customer.map_or(Value::Null, Value::Object));
        data.insert("project", Value::Object(project));
    }
    let address = php_array!["id" => row.id];
    let address = url(services, "forecast_import_edit_project", address)?;
    let options = php_array!["action" => address];
    let form = create_form(services, request, PROJECT_FORM, entities(data), options)?;
    if is_sent(request, &form)? {
        let target = to_target(&values(&form)?);
        let result = mappings.save(A_PROJECT, row.id, &target);
        result.map_err(throwable)?;
        return saved(services, request, PROJECTS);
    }
    let names = (row.name.as_str(), row.client.as_deref());
    let mut parameters = heading(services, (A_PROJECT, row.id), names, row.assignments)?;
    parameters.insert("form", view(&form)?);
    let notes = row.value(&mappings.reservations).map_err(throwable)?;
    parameters.insert("notesRow", notes);
    show(services, request, "edit", parameters)
}

/// `reset($kind, $id, $request)`.
fn reset(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (kind, id) = address_of(arguments);
    if check_token(services, request, "forecast_import_reset")? {
        let mappings = Mappings::new(&services.database);
        mappings.forget(&kind, id).map_err(throwable)?;
        flash(request, "success", UPDATE_SUCCESS)?;
    }
    let route = if kind == A_PROJECT { PROJECTS } else { PEOPLE };
    redirect_to_route(services, request, route)
}

/// `tentative($request)`.
fn tentative(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    let list = |tags: &[String]| PhpArray::list(tags.iter().map(|tag| tag.as_str().into()));
    let mappings = Mappings::new(&services.database);
    let selected = mappings.tentative_tags().map_err(throwable)?;
    let mut tags: Vec<String> = Vec::new();
    for tag in data.tags().into_iter().chain(selected.iter().cloned()) {
        if tag.chars().count() <= LONGEST_TAG && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    let options = php_array![
        TAGS => list(&tags),
        "action" => url(services, TENTATIVE, PhpArray::new())?,
    ];
    let selected = php_array![TAGS => list(&selected)];
    let form = create_form(services, request, TAGS_FORM, selected, options)?;
    if is_sent(request, &form)? {
        let values = values(&form)?;
        let tags = values.get(&TAGS.into()).and_then(Value::as_array);
        let tags = tags.into_iter().flat_map(PhpArray::values);
        let tags: Vec<String> = tags.filter_map(text).collect();
        mappings.save_tentative_tags(&tags).map_err(throwable)?;
        flash(request, "success", UPDATE_SUCCESS)?;
        return redirect_to_route(services, request, PREVIEW);
    }
    let parameters = php_array![
        "steps" => steps(services, request, Some(&data), "tentative")?,
        "data" => data.value(),
        "form" => view(&form)?,
        "supported" => has_planner(),
    ];
    show(services, request, "tentative", parameters)
}

/// `plan($data)`, and its import.
fn import(
    services: &Services,
    request: &RequestHandle,
    mappings: &Mappings<'_>,
    data: &ForecastData,
    is_dry_run: bool,
) -> Result<(Plan, ImportResult), Thrown> {
    let decisions = mappings.decisions(data, None)?;
    let plan = build(services, &locale(request), mappings, data, decisions)?;
    let importer = Importer {
        database: &services.database,
        reservations: &mappings.reservations,
        is_dry_run,
    };
    let result = importer.import(&plan)?;
    Ok((plan, result))
}

/// `preview($request)`.
fn preview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    let mappings = Mappings::new(&services.database);
    let (plan, result) = import(services, request, &mappings, &data, true).map_err(throwable)?;
    let people = by_person(&plan, &result, &mappings.reservations);
    let imported = Some(take(request, SESSION_IMPORTED)?);
    let parameters = php_array![
        "steps" => steps(services, request, Some(&data), "preview")?,
        "data" => data.value(),
        "plan" => plan.value(&data),
        "result" => result.value(),
        "people" => people.map_err(throwable)?,
        "imported" => imported.filter(|one| one.as_array().is_some()).unwrap_or_default(),
        "savedToken" => saved_token(services)?,
        "blocking" => PhpArray::list(BLOCKING.map(Value::from)),
        "capabilities" => capabilities(),
    ];
    show(services, request, "preview", parameters)
}

/// `import($data)`: writes the plans, and keeps the numbers for the next page.
fn write(
    services: &Services,
    request: &RequestHandle,
    data: &ForecastData,
) -> Result<PhpArray, Thrown> {
    if !has_planner() {
        let message = "The Weekly Planner (PlannerBundle) is not installed.";
        return Err(Thrown::new("RuntimeException", message, 0));
    }
    let mappings = Mappings::new(&services.database);
    let (_, result) = import(services, request, &mappings, data, false)?;
    let removed = result.plans_removed + result.plans_shortened;
    let mut numbers = result.counts();
    numbers.insert("planningsCreated", number(result.plans_created));
    numbers.insert("planningsRemoved", number(removed));
    numbers.insert("begin", data.begin.format(DAY).into());
    Ok(numbers)
}

/// `run($request)`.
fn run(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let Some(data) = data_of(services)? else {
        flash(request, "error", EXPIRED)?;
        return redirect_to_route(services, request, PREVIEW);
    };
    if check_token(services, request, "forecast_import_run")? {
        // The data must be that of the page with the preview.
        if sent(request, "read")?.as_deref() == Some(data.version().as_str()) {
            match write(services, request, &data) {
                Ok(numbers) => keep(request, SESSION_IMPORTED, numbers)?,
                Err(error) => {
                    flash_error(request, &error.message.to_string_lossy(), UPDATE_ERROR)?;
                }
            }
        } else {
            flash(request, "warning", "forecast_import.read_since_preview")?;
        }
    }
    redirect_to_route(services, request, PREVIEW)
}

/// `clearToken($request)`.
fn clear_token(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if check_token(services, request, "forecast_import_token")? {
        store::clear_token(&services.database).map_err(throwable)?;
        flash(request, "success", "forecast_import.token_cleared")?;
    }
    let is_preview = sent(request, "back")?.as_deref() == Some("preview");
    let route = if is_preview { PREVIEW } else { ROUTE };
    redirect_to_route(services, request, route)
}

/// `removeAll($request)`.
fn remove_all(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if check_token(services, request, "forecast_import_remove")?
        && request.with(|request| is_on(request.request(), "confirm"))
    {
        let mappings = Mappings::new(&services.database);
        let importer = Importer {
            database: &services.database,
            reservations: &mappings.reservations,
            is_dry_run: false,
        };
        let count = importer.remove_all().map_err(throwable)?;
        flash_count(request, "removed", count)?;
    }
    redirect_to_route(services, request, ROUTE)
}
