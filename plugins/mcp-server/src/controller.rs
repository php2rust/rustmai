//! `Controller/McpController.php`: the only address of the plugin.
//!
//! It has no session and no stream of events. Both are optional in the
//! protocol.

use std::sync::Arc;

use kimai_rs::controller::action;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::{ContentValue, Request};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::server::{
    INVALID_REQUEST, PARSE_ERROR, PROTOCOL_VERSIONS, RpcError, handle, supports_protocol_version,
};

pub(crate) const PATH: &str = "/api/mcp";
const CLASS: &str = "KimaiPlugin\\McpBundle\\Controller\\McpController";
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;
const OK: i64 = 200;
const ACCEPTED: i64 = 202;
const BAD_REQUEST: i64 = 400;
const METHOD_NOT_ALLOWED: i64 = 405;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let action = action(services, CLASS, "endpoint", vec![], endpoint);
    Class::new(CLASS).with_method(action)
}

fn json<const N: usize>(
    data: PhpArray,
    status: i64,
    headers: [(&str, &str); N],
) -> Result<Response, Throwable> {
    let response = JsonResponse::new(Value::Array(data), status, headers, false);
    Ok(response.map_err(throwable)?.into())
}

fn refusal(error: RpcError) -> Result<Response, Throwable> {
    json(error.answer_to(Value::Null), BAD_REQUEST, [])
}

/// `endpoint($request)`.
fn endpoint(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let method = request.with_mut(Request::get_method).map_err(throwable)?;
    if method.as_bytes() != b"POST" {
        let error = "This MCP endpoint only supports POST. It issues no SSE stream and holds no \
                     sessions.";
        let headers = [("Allow", "POST")];
        return json(php_array!["error" => error], METHOD_NOT_ALLOWED, headers);
    }

    let version = request.with(|request| request.headers().get("MCP-Protocol-Version", None));
    if let Some(version) = version {
        let version = version.to_string_lossy();
        if !supports_protocol_version(&version) {
            let supported = PROTOCOL_VERSIONS.join(", ");
            let message =
                format!("Unsupported MCP-Protocol-Version \"{version}\". Supported: {supported}.");
            return refusal(RpcError::new(INVALID_REQUEST, message));
        }
    }

    let content = request.with_mut(|request| request.get_content(false));
    let content = match content.map_err(throwable)? {
        ContentValue::String(content) => content,
        ContentValue::Resource(_) => PhpString::default(),
    };
    let message = match decode_assoc(content.as_bytes(), DEPTH, false) {
        Ok(message) => message,
        Err(error) => {
            let message = format!("Invalid JSON: {}", error.message());
            return refusal(RpcError::new(PARSE_ERROR, message));
        }
    };
    let message = match message {
        Value::Array(message) if !message.is_list() => message,
        _ => {
            let message = "Expected a single JSON-RPC message object. Batches are not supported.";
            return refusal(RpcError::new(INVALID_REQUEST, message));
        }
    };
    let headers = ResponseHeaderBag::new([("", ""); 0]).map_err(throwable)?;
    match handle(services, request, &message)? {
        Some(answer) => json(answer, OK, []),
        None => Response::new(None::<&str>, ACCEPTED, headers).map_err(throwable),
    }
}
