//! The listeners for requests to the API: the format and the body listener of
//! `FOSRestBundle`, `SessionCsrfProtectionSubscriber` and
//! `AjaxAuthenticationSubscriber`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::url::rawurldecode;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::{ContentValue, Request};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::event::{ExceptionEvent, RequestEvent};
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_http_kernel::http_kernel::{KernelEvents, response_handle};
use symfony_security_core::Error;
use symfony_security_core::exception::Class;

use super::listen;
use crate::api::is_api_path;
use crate::error::throwable;
use crate::security::api::uses_api_firewall;
use crate::services::Services;

/// `Constants::SOFTWARE` of Kimai, which its scripts send in
/// `X-Requested-With`. The clients of the API know it, so it does not follow
/// the name of this product.
const CLIENT: &str = "Kimai";
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;
/// The content types of a form.
const FORM_TYPES: [&str; 2] = ["multipart/form-data", "application/x-www-form-urlencoded"];

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let name = KernelEvents::REQUEST;
    listen(services, dispatcher, name, 34, choose_format)?;
    listen(services, dispatcher, name, 10, read_body)?;
    // Before the firewall, so that it never sees a forged request.
    listen(services, dispatcher, name, 9, refuse_forged_request)?;
    // Kimai has the priority 1, and its firewall adds a listener with the same
    // priority later. The firewall of Symfony 8 has its listener from the start.
    let name = KernelEvents::EXCEPTION;
    listen(services, dispatcher, name, 2, answer_script)
}

/// `FormatListener`: the API answers with JSON.
fn choose_format(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    event.get_request().with_mut(|request| {
        if is_api_path(request)? {
            request.set_request_format(Some(PhpString::from("json")));
        }
        Ok(())
    })
}

/// `xWwwFormEncodedLike($data)`: the values as a form sends them.
fn as_form(data: &PhpArray) -> PhpArray {
    let values = data.iter().map(|(name, value)| {
        let value = match value {
            Value::Array(items) => Value::Array(as_form(items)),
            Value::Bool(false) => Value::Null,
            value => Value::String(value.to_php_string().unwrap_or_default()),
        };
        (name.clone(), value)
    });
    values.collect()
}

/// `CamelKeysNormalizer`: `fixed_rate` is the same name as `fixedRate`.
fn with_camel_keys(data: &PhpArray) -> Result<PhpArray, Throwable> {
    let mut normalized = PhpArray::new();
    for (name, value) in data.iter() {
        let text = String::from_utf8_lossy(&name.bytes()).into_owned();
        let camel = camel_key(&text);
        let is_new = camel != text;
        let key = if is_new {
            Key::from(camel.as_str())
        } else {
            name.clone()
        };
        if is_new && normalized.contains_key(&key) {
            let error = format!(
                "The key \"{text}\" is invalid as it will override the existing key \"{camel}\""
            );
            return Err(HttpException::bad_request(HttpArgs::message(error)).throwable());
        }
        let value = match value {
            Value::Array(items) => Value::Array(with_camel_keys(items)?),
            value => value.clone(),
        };
        normalized.insert(key, value);
    }
    Ok(normalized)
}

/// The name without the underscores before letters and digits.
fn camel_key(name: &str) -> String {
    let mut camel = String::with_capacity(name.len());
    let mut characters = name.chars().peekable();
    while let Some(character) = characters.next() {
        match characters.next_if(char::is_ascii_alphanumeric) {
            Some(next) if character == '_' => camel.push(next.to_ascii_uppercase()),
            Some(next) => {
                camel.push(character);
                camel.push(next);
            }
            None => camel.push(character),
        }
    }
    camel
}

fn header(request: &Request, name: &str) -> Option<String> {
    let value = request.headers().get(name, None)?;
    Some(value.to_string_lossy().into_owned())
}

/// The format of the body.
enum BodyFormat {
    /// The body is not for this listener.
    Unknown,
    /// PHP read the fields of the form.
    Form,
    Json,
}

fn body_format(request: &mut Request) -> Result<BodyFormat, Throwable> {
    let method = request.get_method().map_err(throwable)?;
    let has_body = [&b"POST"[..], b"PUT", b"PATCH", b"DELETE"].contains(&method.as_bytes());
    if !has_body || !is_api_path(request)? {
        return Ok(BodyFormat::Unknown);
    }
    let format = match header(request, "Content-Type") {
        Some(kind) => {
            let name = kind.split(';').next().unwrap_or_default();
            if FORM_TYPES.contains(&name) {
                return Ok(BodyFormat::Form);
            }
            request.get_format(Some(kind.as_bytes()), false)
        }
        None => request.get_request_format(None).map_err(throwable)?,
    };
    Ok(match format {
        Some(format) if format.as_bytes() == b"json" => BodyFormat::Json,
        _ => BodyFormat::Unknown,
    })
}

/// The parameters of a JSON body; `None` for an empty body.
fn json_parameters(request: &mut Request) -> Result<Option<PhpArray>, Throwable> {
    let ContentValue::String(body) = request.get_content(false).map_err(throwable)? else {
        return Ok(None);
    };
    if ["", "0"].contains(&&*body.to_string_lossy()) {
        return Ok(None);
    }
    let Ok(Value::Array(data)) = decode_assoc(body.as_bytes(), DEPTH, false) else {
        let arguments = HttpArgs::message("Invalid json message received");
        return Err(HttpException::bad_request(arguments).throwable());
    };
    Ok(Some(as_form(&data)))
}

/// `BodyListener`: a JSON body gives the parameters of the request.
fn read_body(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    event.get_request().with_mut(|request| {
        let data = match body_format(request)? {
            BodyFormat::Unknown => None,
            BodyFormat::Form => Some(request.request().all().clone()),
            BodyFormat::Json => json_parameters(request)?,
        };
        let Some(data) = data else {
            return Ok(());
        };
        let data = with_camel_keys(&data)?;
        request.request_mut().replace(data).map_err(throwable)
    })
}

/// `SessionCsrfProtectionSubscriber`: a request with a session that changes
/// data must come from the pages of this application.
fn refuse_forged_request(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let is_forged = event.get_request().with_mut(is_forged)?;
    if is_forged {
        let arguments = HttpArgs::message("API request with session authentication is refused");
        return Err(HttpException::access_denied(arguments).throwable());
    }
    Ok(())
}

fn is_forged(request: &mut Request) -> Result<bool, Throwable> {
    if request.is_method_safe().map_err(throwable)? {
        return Ok(false);
    }
    let path = request.get_path_info().map_err(throwable)?;
    // The router matches the decoded path, such as "/%61pi/users".
    if !rawurldecode(path.as_bytes()).starts_with(b"/api/") || uses_api_firewall(request)? {
        return Ok(false);
    }
    // The browser sets this header, and a page cannot change it.
    if let Some(site) = header(request, "Sec-Fetch-Site") {
        return Ok(site != "same-origin");
    }
    // A form of another site cannot send this header, and a script of another
    // site needs a permission that this application does not give.
    Ok(header(request, "X-Requested-With").as_deref() != Some(CLIENT))
}

/// A script of the pages sent the request.
fn is_script(request: &RequestHandle) -> bool {
    request.with(|request| {
        let requested_with = header(request, "X-Requested-With").unwrap_or_default();
        request.is_xml_http_request() || requested_with.to_lowercase().contains("kimai")
    })
}

/// `AjaxAuthenticationSubscriber`: a script gets a short answer, not the
/// sign-in page. It then sends the user to the sign-in page.
fn answer_script(services: &Services, event: &mut ExceptionEvent) -> Result<(), Throwable> {
    if services.current_user()?.is_some() && services.is_granted("IS_AUTHENTICATED_FULLY")? {
        return Ok(());
    }
    if !is_script(event.get_request()) {
        return Ok(());
    }
    let Some(error) = event.get_throwable().downcast_ref::<Error>() else {
        return Ok(());
    };
    let text = match error.class {
        Class::AuthenticationExpired => "Session expired",
        Class::AccessDenied(_) => "Access denied",
        _ if error.is_authentication_exception() => "Authentication problem",
        _ => return Ok(()),
    };
    let headers = ResponseHeaderBag::new([("Login-Required", "1")]).map_err(throwable)?;
    let response = Response::new(Some(text), 403, headers).map_err(throwable)?;
    event.set_response(response_handle(response));
    Ok(())
}
