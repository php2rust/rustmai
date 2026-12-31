//! `InlineEditController.php`.

use std::sync::Arc;

use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, locale, number_of, signed_in,
};
use kimai_rs::doctrine::entity::{id_of, read_text, related};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::choices::{Choices, permits_global_activities, related_id};
use crate::editor::Editor;
use crate::is_enabled;
use crate::options::Options;
use crate::quick_creator::{Failure, QuickCreator, permissions};

const CLASS: &str = "KimaiPlugin\\InlineTimesheetEditBundle\\Controller\\InlineEditController";
/// The name of the token and of the translations.
const DOMAIN: &str = "inline_timesheet_edit";
const UNPROCESSABLE: i64 = 422;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let action = |name, body: Body| action(services, CLASS, name, vec![], body);
    Class::new(CLASS)
        .with_method(action("entries", entries))
        .with_method(action("options", options))
        .with_method(action("createProject", create_project))
        .with_method(action("createActivity", create_activity))
        .with_method(action("save", save))
}

fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `getEnabledUser()`.
fn enabled_user(services: &Services) -> Result<User, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let user = signed_in(services)?;
    if is_enabled(&user) {
        return Ok(user);
    }
    Err(throwable(SecurityError::access_denied("Access Denied.")))
}

/// `(string) $request->request->get($name)`.
fn sent(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    let value = value.map_err(throwable)?.to_php_string();
    Ok(value.unwrap_or_default().to_string_lossy().into_owned())
}

/// `$request->request->getInt($name)`.
fn sent_number(request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
    request.with(|request| number_of(request.request(), name))
}

fn has_token(services: &Services, request: &RequestHandle) -> Result<bool, Throwable> {
    let token = CsrfToken::new(DOMAIN, Some(&sent(request, "_token")?));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    is_valid.map_err(throwable)
}

/// `respondWithError()` with the text for the user.
fn refuse(request: &RequestHandle, failure: Failure) -> Result<Response, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let message = failure.message(|key| {
        let text = translator.trans(Some(key.as_bytes()), &PhpArray::new(), Some(DOMAIN), None);
        let text = text.map_err(throwable)?;
        Ok(text.to_string_lossy().into_owned())
    })?;
    json(php_array!["message" => message], UNPROCESSABLE)
}

/// `entries($request)`.
fn entries(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = enabled_user(services)?;
    let ids = request.with(|request| request.query().get("ids", Value::Null));
    let ids = ids.map_err(throwable)?.to_php_string().unwrap_or_default();
    let ids = ids.to_string_lossy();
    let ids: Vec<i64> = ids.split(',').map(|id| to_int(&id.into())).collect();
    let choices = choices(services, &user)?;
    let entries = editor(services, &choices, request, &user).describe(&ids)?;
    json(php_array!["entries" => StdClass::object(entries)], 200)
}

fn choices<'a>(services: &'a Services, user: &User) -> Result<Choices<'a>, Throwable> {
    Ok(Choices {
        database: &services.database,
        viewer: services.viewer(user)?,
    })
}

fn editor<'a>(
    services: &'a Services,
    choices: &'a Choices<'a>,
    request: &'a RequestHandle,
    user: &'a User,
) -> Editor<'a> {
    Editor {
        options: Options { services, choices },
        request,
        user,
    }
}

/// `options()`.
fn options(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = enabled_user(services)?;
    let choices = &choices(services, &user)?;
    let is_granted = |permission: &str| services.is_granted(permission).map_err(Failure::from);
    let quick_create = permissions(choices, is_granted);
    let options = Options { services, choices };
    let described = quick_create.and_then(|quick_create| {
        let mut options = options.describe()?;
        options.insert(Key::from("quickCreate"), quick_create.into());
        Ok(options)
    });
    match described {
        Ok(options) => json(options, 200),
        Err(failure) => refuse(request, failure),
    }
}

/// `respondToCreate($request, $create)`.
fn respond(
    services: &Arc<Services>,
    request: &RequestHandle,
    create: impl Fn(&QuickCreator<'_>) -> Result<PhpArray, Failure>,
) -> Result<Response, Throwable> {
    let user = enabled_user(services)?;
    if !has_token(services, request)? {
        return refuse(request, Failure::Refused("quick_create.failed"));
    }
    match create(&QuickCreator::new(services, request, &user)?) {
        Ok(data) => json(data, 200),
        Err(failure) => refuse(request, failure),
    }
}

/// `createProject($request)`.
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
        Ok(php_array![
            "id" => id_of(&project)?.unwrap_or_default(),
            "name" => read_text(&project, "name")?,
            "customer" => customer.transpose()?.unwrap_or_default(),
            "globalActivities" => permits_global_activities(&project)?,
        ])
    })
}

/// `createActivity($request)`.
fn create_activity(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    respond(services, request, |creator| {
        let project = creator.choices.project(sent_number(request, "project")?)?;
        let activity = creator.create_activity(&sent(request, "name")?, project)?;
        Ok(php_array![
            "id" => id_of(&activity)?.unwrap_or_default(),
            "name" => read_text(&activity, "name")?,
            "projectId" => related_id(&activity, "project")?.unwrap_or_default(),
        ])
    })
}

/// `getChanges($request)`: the texts of the array `changes`.
fn changes(request: &RequestHandle) -> Result<Vec<(String, String)>, Throwable> {
    let changes = request.with(|request| request.request().all_of("changes"));
    let changes = changes.map_err(throwable)?;
    let texts = changes.iter().filter_map(|(field, value)| match value {
        Value::String(value) => {
            let field = String::from_utf8_lossy(&field.bytes()).into_owned();
            Some((field, value.to_string_lossy().into_owned()))
        }
        _ => None,
    });
    Ok(texts.collect())
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = enabled_user(services)?;
    let choices = choices(services, &user)?;
    let editor = editor(services, &choices, request, &user);
    let record = editor.find(sent_number(request, "timesheet")?)?;
    let is_valid = record.is_some() && has_token(services, request)?;
    let Some(record) = record.filter(|_| is_valid) else {
        return refuse(request, Failure::Refused("inline_edit.not_editable"));
    };
    match editor.update(&record, &changes(request)?) {
        Ok(()) => json(php_array!["saved" => true], 200),
        Err(failure) => refuse(request, failure),
    }
}
