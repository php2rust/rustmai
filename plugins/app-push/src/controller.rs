//! `Controller/*.php`: the addresses for the apps.

use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use kimai_rs::api::no_content;
use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::php::with_output;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::streamed_response::{self, CallbackOrChunks, echo, flush};
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::marker::ChangeMarker;
use crate::pusher::push;
use crate::servers::Servers;
use crate::store::EndpointStore;

const ENDPOINTS: &str = "KimaiPlugin\\AppPushBundle\\Controller\\EndpointController";
const STREAM: &str = "KimaiPlugin\\AppPushBundle\\Controller\\StreamController";
const PERMISSION: &str = "view_own_timesheet";
/// The characters of the name of an endpoint.
const NAME_LENGTH: usize = 100;
/// The app connects again after this time.
const DURATION: Duration = Duration::from_mins(30);
/// A line without a meaning keeps the connection open.
const PING: Duration = Duration::from_secs(50);
const PAUSE: Duration = Duration::from_secs(1);

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let endpoints = Class::new(ENDPOINTS)
        .with_method(action(services, ENDPOINTS, "list", vec![], list))
        .with_method(action(services, ENDPOINTS, "add", vec![], add))
        .with_method(action(services, ENDPOINTS, "remove", vec![], remove))
        .with_method(action(services, ENDPOINTS, "test", vec![], test));
    let stream = action(services, STREAM, "__invoke", vec![], events);
    vec![endpoints, Class::new(STREAM).with_method(stream)]
}

/// `userId()`.
fn user_id(services: &Services) -> Result<i64, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    Ok(signed_in(services)?.id())
}

fn store(services: &Services) -> Result<EndpointStore, Throwable> {
    let user = user_id(services)?;
    Ok(EndpointStore::new(&services.config().data_dir, user))
}

/// `$this->json($data, $status)`.
fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `trim((string) $request->getPayload()->get($name, …))`: a value of the body,
/// or nothing.
fn sent(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    let payload = request.with_mut(Request::get_payload).map_err(throwable)?;
    let value = payload.get(name, Value::Null).map_err(throwable)?;
    Ok(trimmed(&value))
}

fn trimmed(value: &Value) -> Option<String> {
    let text = value.to_php_string().filter(|_| !value.is_null())?;
    Some(text.to_string_lossy().trim().to_owned())
}

/// `list()`.
fn list(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    let endpoints = store(services)?.all().into_iter().map(|endpoint| {
        Value::from(php_array![
            "url" => endpoint.url,
            "name" => endpoint.name,
            "registered" => endpoint.registered,
        ])
    });
    json(PhpArray::list(endpoints), 200)
}

/// `add($request)`.
fn add(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let store = store(services)?;
    let endpoint = sent(request, "endpoint")?.unwrap_or_default();
    let name = sent(request, "name")?.unwrap_or_default();
    let name: String = name.chars().take(NAME_LENGTH).collect();
    if !Servers::from_environment().is_allowed(&endpoint) {
        let message = "Endpoint not accepted: it must be an https URL of an allowed push server.";
        return json(php_array!["message" => message], 400);
    }
    store.add(&endpoint, &name).map_err(throwable)?;
    json(php_array!["endpoint" => endpoint, "name" => name], 201)
}

/// `remove($request)`. Some apps send no body with `DELETE`, so the address can
/// also have the endpoint.
fn remove(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let store = store(services)?;
    let endpoint = if let Some(endpoint) = sent(request, "endpoint")? {
        endpoint
    } else {
        let endpoint = request.with(|request| request.query().get("endpoint", Value::Null));
        trimmed(&endpoint.map_err(throwable)?).unwrap_or_default()
    };
    if store.remove(&endpoint).map_err(throwable)? {
        return no_content();
    }
    json(php_array!["message" => "Unknown endpoint."], 404)
}

/// `test()`: sends a message to the endpoints of the user.
fn test(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    let user = user_id(services)?;
    json(push(&services.config().data_dir, &[user]), 200)
}

/// Sends the news until the app closes the connection.
fn stream(marker: &ChangeMarker) {
    let mut last = marker.read();
    echo(format!("retry: 5000\n\nevent: ready\ndata: {last}\n\n"));
    flush();
    let start = Instant::now();
    let mut ping = start;
    while start.elapsed() < DURATION && !with_output(|output| output.connection_aborted) {
        sleep(PAUSE);
        let current = marker.read();
        if current != last {
            echo(format!("event: change\ndata: {current}\n\n"));
            last = current;
        } else if ping.elapsed() >= PING {
            echo(": ping\n\n");
        } else {
            continue;
        }
        flush();
        ping = Instant::now();
    }
}

/// `__invoke($marker, $connection)`.
fn events(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    let marker = ChangeMarker::new(&services.config().data_dir, user_id(services)?);
    // The answer takes minutes, and nobody needs the connection to the database.
    let manager = services.database.manager().map_err(throwable)?;
    manager.get_connection().close();

    let callback = CallbackOrChunks::Callback(Arc::new(move || {
        stream(&marker);
        Ok(())
    }));
    let headers = [
        ("Content-Type", "text/event-stream; charset=utf-8"),
        ("Cache-Control", "no-cache, no-transform"),
        ("X-Accel-Buffering", "no"),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    streamed_response::new(callback, 200, headers).map_err(throwable)
}
