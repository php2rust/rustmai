//! `Controller/ChatController.php`.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, deny_access_unless_granted, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::entries::Entries;
use crate::openai::OpenAi;
use crate::settings::api_key;

const CLASS: &str = "KimaiPlugin\\AIBundle\\Controller\\ChatController";
const OK: i64 = 200;
const BAD_REQUEST: i64 = 400;
const FAILED: i64 = 500;
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;
const NO_KEY: &str = "AI service not configured. Please contact your administrator.";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let actions: [(_, Body); 4] = [
        ("chatAction", chat),
        ("parseTimelogAction", parse),
        ("previewEntriesAction", preview),
        ("submitEntriesAction", submit),
    ];
    actions
        .into_iter()
        .fold(Class::new(CLASS), |class, (name, body)| {
            class.with_method(action(services, CLASS, name, vec![], body))
        })
}

fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

fn refuse(message: &str) -> Result<Response, Throwable> {
    json(php_array!["error" => message], BAD_REQUEST)
}

/// The answer, or the text of an exception after `start`.
fn answer(start: &str, result: Result<PhpArray, Thrown>) -> Result<Response, Throwable> {
    match result {
        Ok(data) => json(data, OK),
        Err(error) => {
            let message = format!("{start}: {}", error.message);
            json(php_array!["error" => message], FAILED)
        }
    }
}

/// The user of the session.
fn user(services: &Services) -> Result<User, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    signed_in(services)
}

/// The text of a field. PHP takes `0` as empty.
fn field(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    let value = request.with(|request| request.request().get_string(name, ""));
    let value = value.map_err(throwable)?.to_string_lossy().into_owned();
    Ok((!matches!(value.as_str(), "" | "0")).then_some(value))
}

fn openai(services: &Services) -> Result<Option<OpenAi>, Throwable> {
    let key = api_key(&services.database).map_err(throwable)?;
    Ok(key.map(OpenAi))
}

fn today(user: &User) -> Result<String, Thrown> {
    Ok(DateTimeFactory::for_user(user)?.date("")?.format("Y-m-d"))
}

/// `chatAction($request)`.
fn chat(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = user(services)?;
    let Some(openai) = openai(services)? else {
        return refuse(NO_KEY);
    };
    let Some(message) = field(request, "message")? else {
        return refuse("Message is required");
    };
    let result = today(&user).and_then(|date| {
        let answer = openai.chat(&message, user.display_name(), &date)?;
        Ok(php_array!["response" => answer.content, "usage" => answer.usage])
    });
    answer("Failed to get AI response", result)
}

/// `parseTimelogAction($request)`.
fn parse(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = user(services)?;
    let Some(openai) = openai(services)? else {
        return refuse(NO_KEY);
    };
    let Some(log) = field(request, "timelog")? else {
        return refuse("Time log is required");
    };
    let result = today(&user).and_then(|date| {
        let entries = openai.parse(&log, &date)?;
        let preview = Entries::new(services, &user)?.preview(&entries)?;
        Ok(php_array!["entries" => entries, "preview" => preview])
    });
    answer("Failed to parse time log", result)
}

/// `previewEntriesAction($request)`.
fn preview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = user(services)?;
    let Some(entries) = field(request, "entries")? else {
        return refuse("Entries are required");
    };
    let entries = decode_assoc(entries.as_bytes(), DEPTH, false).unwrap_or(Value::Null);
    let result = Entries::new(services, &user).and_then(|service| service.preview(&entries));
    let result = result.map(|preview| php_array!["preview" => preview]);
    answer("Failed to preview entries", result)
}

/// `submitEntriesAction($request)`.
fn submit(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    const FAILURE: &str = "Failed to create entries";
    let user = user(services)?;
    let Some(entries) = field(request, "entries")? else {
        return refuse("Entries are required");
    };
    let entries = match decode_assoc(entries.as_bytes(), DEPTH, false) {
        Ok(Value::Array(entries)) if !entries.is_empty() => entries,
        Ok(_) => return refuse("No valid entries found"),
        Err(error) => {
            let message = format!("Invalid JSON in entries: {}", error.message());
            return answer(FAILURE, Err(kimai_rs::mail::exception(message)));
        }
    };
    let result = Entries::new(services, &user).and_then(|service| service.store(&entries));
    let result = result.map(|count| {
        php_array![
            "success" => true,
            "message" => format!("Successfully created {count} time entries"),
            "entries_created" => count,
        ]
    });
    answer(FAILURE, result)
}
