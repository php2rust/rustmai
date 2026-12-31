//! `CorsListener` and `CacheableResponseVaryListener` of `NelmioCorsBundle`
//! with `config/packages/nelmio_cors.yaml`: the pages of all servers can use
//! the API, but without the cookies of the user.
//!
//! The bundle: copyright (c) 2011 Nelmio, MIT licence.

use std::sync::Arc;

use php2rs_compatibility_tools::value::PhpString;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::event::{RequestEvent, ResponseEvent};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::{KernelEvents, response_handle};

use super::listen;
use crate::error::throwable;
use crate::services::Services;

/// The path of the settings.
const PATH: &[u8] = b"/api/";
/// `allow_methods`.
const METHODS: [&str; 6] = ["GET", "OPTIONS", "POST", "PUT", "PATCH", "DELETE"];
/// `allow_headers`.
const HEADERS: [&str; 4] = [
    "content-type",
    "authorization",
    "x-auth-user",
    "x-auth-token",
];
/// `SIMPLE_HEADERS`: a page can always send these.
const SIMPLE_HEADERS: [&str; 4] = ["accept", "accept-language", "content-language", "origin"];
/// `expose_headers`.
const EXPOSED: &str = "x-page, x-total-count, x-total-pages, x-per-page";
/// `max_age`, in seconds.
const MAX_AGE: &str = "3600";

const ORIGIN: &str = "Origin";
const REQUEST_METHOD: &str = "Access-Control-Request-Method";
const REQUEST_HEADERS: &str = "Access-Control-Request-Headers";
const PRIVATE_NETWORK: &str = "Access-Control-Request-Private-Network";
const ALLOW_ORIGIN: &str = "Access-Control-Allow-Origin";
const ALLOW_METHODS: &str = "Access-Control-Allow-Methods";

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    listen(services, dispatcher, KernelEvents::REQUEST, 250, answer)?;
    let name = KernelEvents::RESPONSE;
    listen(services, dispatcher, name, 0, permit)?;
    listen(services, dispatcher, name, -15, vary)
}

fn header(request: &Request, name: &str) -> Option<String> {
    let value = request.headers().get(name, None);
    value.map(|value| value.to_string_lossy().into_owned())
}

fn set(headers: &mut ResponseHeaderBag, name: &str, value: &str) -> Result<(), Throwable> {
    headers.set(name.as_bytes(), value, true).map_err(throwable)
}

/// `checkOrigin($request, $options)`: the pages of other servers can use only
/// the API.
fn is_permitted(request: &RequestHandle) -> Result<bool, Throwable> {
    let path = request.with_mut(Request::get_path_info);
    let path = path.map_err(throwable)?;
    Ok(path.as_bytes().starts_with(PATH))
}

/// The origin of a request from the page of a server.
fn origin(request: &RequestHandle) -> Option<String> {
    request.with(|request| header(request, ORIGIN))
}

/// `onKernelRequest($event)`: answers the question of a browser before the
/// request itself.
fn answer(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let request = event.get_request().clone();
    let Some(origin) = origin(&request) else {
        return Ok(());
    };
    let is_question = request.with_mut(|request| {
        let headers = request.headers();
        let has_question = headers.has(REQUEST_METHOD) || headers.has(PRIVATE_NETWORK);
        let method = request.get_method().map_err(throwable)?;
        Ok::<_, Throwable>(has_question && method.as_bytes() == b"OPTIONS")
    })?;
    if is_question {
        let origin = is_permitted(&request)?.then_some(origin);
        let response = request.with(|request| preflight(request, origin.as_deref()))?;
        event.set_response(response_handle(response));
    }
    Ok(())
}

/// `getPreflightResponse($request, $options)`. No other server can use an
/// address without an `origin`.
fn preflight(request: &Request, origin: Option<&str>) -> Result<Response, Throwable> {
    let mut response = Response::default();
    response.set_vary(ORIGIN, true).map_err(throwable)?;
    let Some(origin) = origin else {
        return Ok(response);
    };
    let headers = response.headers_mut();
    set(headers, ALLOW_METHODS, &METHODS.join(", "))?;
    set(headers, "Access-Control-Allow-Headers", &HEADERS.join(", "))?;
    set(headers, "Access-Control-Max-Age", MAX_AGE)?;
    set(headers, ALLOW_ORIGIN, origin)?;

    let network = header(request, PRIVATE_NETWORK);
    if network.is_some_and(|value| value.eq_ignore_ascii_case("true")) {
        refuse(&mut response, 400, "Private Network Access is not allowed.")?;
    }
    let method = header(request, REQUEST_METHOD).unwrap_or_default();
    if !METHODS.contains(&method.to_uppercase().as_str()) {
        response.set_status_code(405, None).map_err(throwable)?;
        return Ok(response);
    }
    if !METHODS.contains(&method.as_str()) {
        // A browser compares the name as it has sent it.
        let methods = format!("{}, {method}", METHODS.join(", "));
        set(response.headers_mut(), ALLOW_METHODS, &methods)?;
    }

    let names = header(request, REQUEST_HEADERS).unwrap_or_default();
    let names = names.trim().to_lowercase();
    let mut names = names.split(',').map(|name| name.trim_start_matches(' '));
    let is_permitted = |name: &str| SIMPLE_HEADERS.contains(&name) || HEADERS.contains(&name);
    let is_empty = header(request, REQUEST_HEADERS).is_none_or(|names| names.is_empty());
    if !is_empty && let Some(name) = names.find(|name| !is_permitted(name)) {
        let text = htmlspecialchars(format!("Unauthorized header {name}").as_bytes());
        refuse(&mut response, 400, &String::from_utf8_lossy(&text))?;
    }
    Ok(response)
}

fn refuse(response: &mut Response, status: i64, text: &str) -> Result<(), Throwable> {
    response.set_status_code(status, None).map_err(throwable)?;
    response
        .set_content(Some(PhpString::from(text)))
        .map_err(throwable)?;
    Ok(())
}

/// `onKernelResponse($event)`: the page can read the answer.
fn permit(_: &Services, event: &mut ResponseEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let request = event.get_request().clone();
    let Some(origin) = origin(&request) else {
        return Ok(());
    };
    if !is_permitted(&request)? {
        return Ok(());
    }
    event.get_response().with_mut(|response| {
        if response.headers().has(ALLOW_METHODS) {
            // The answer to the question of a browser.
            return Ok(());
        }
        let headers = response.headers_mut();
        set(headers, ALLOW_ORIGIN, &origin)?;
        set(headers, "Access-Control-Expose-Headers", EXPOSED)
    })
}

/// `CacheableResponseVaryListener`.
fn vary(_: &Services, event: &mut ResponseEvent) -> Result<(), Throwable> {
    event.get_response().with_mut(|response| {
        let names = response.get_vary();
        let has_origin = names
            .iter()
            .any(|name| name.as_bytes() == ORIGIN.as_bytes());
        if has_origin || !response.is_cacheable().map_err(throwable)? {
            return Ok(());
        }
        let names = std::iter::once(PhpString::from(ORIGIN)).chain(names);
        let names: Vec<_> = names.map(Some).collect();
        response.set_vary(names, true).map_err(throwable)?;
        Ok(())
    })
}
