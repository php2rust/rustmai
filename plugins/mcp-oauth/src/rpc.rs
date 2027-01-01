//! `Controller/McpController.php`: the messages of the protocol.

use std::sync::Arc;

use kimai_rs::controller::{action, signed_in};
use kimai_rs::error::{exception, throwable};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::ContentValue;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::bearer::only_post;
use crate::tools::Context;

const CLASS: &str = "KimaiPlugin\\McpBundle\\Controller\\McpController";
const PROTOCOL_VERSION: &str = "2024-11-05";
/// What an agent reads before it uses the tools.
const INSTRUCTIONS: &str = include_str!("instructions.txt");
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;

const PARSE_ERROR: (i64, &str) = (-32700, "Parse error");
const INVALID_REQUEST: (i64, &str) = (-32600, "Invalid Request");
const UNKNOWN_METHOD: (i64, &str) = (-32601, "Method not found.");
const INTERNAL_ERROR: (i64, &str) = (-32603, "Internal server error.");

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "mcpAction", vec![], message))
        .with_method(action(
            services,
            CLASS,
            "mcpGetAction",
            vec![],
            |_, _, _| only_post(),
        ))
}

fn json(id: Value, name: &str, content: PhpArray) -> Result<Response, Throwable> {
    let data = php_array!["jsonrpc" => "2.0", "id" => id, name => content];
    let headers = [("Content-Type", "application/json")];
    let response = JsonResponse::new(data.into(), 200, headers, false);
    Ok(response.map_err(throwable)?.into())
}

/// `jsonRpcError($id, $code, $message)`.
fn refusal(id: Value, (code, message): (i64, &str)) -> Result<Response, Throwable> {
    json(
        id,
        "error",
        php_array!["code" => code, "message" => message],
    )
}

/// `initialize()`.
fn initialize() -> PhpArray {
    php_array![
        "protocolVersion" => PROTOCOL_VERSION,
        "serverInfo" => php_array!["name" => "kimai-mcp-bridge", "version" => "1.0.0"],
        "instructions" => INSTRUCTIONS.trim_end(),
        "capabilities" => php_array!["tools" => php_array!["listChanged" => false]],
    ]
}

/// `mcpAction($request)`.
fn message(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let body = request.with_mut(|request| request.get_content(false));
    let body = match body.map_err(throwable)? {
        ContentValue::String(content) => content,
        ContentValue::Resource(_) => PhpString::default(),
    };
    let Ok(Value::Array(message)) = decode_assoc(body.as_bytes(), DEPTH, false) else {
        return refusal(Value::Null, PARSE_ERROR);
    };
    let id = message
        .get(&Key::from("id"))
        .cloned()
        .unwrap_or(Value::Null);
    let method = match message.get(&Key::from("method")) {
        Some(Value::String(method)) if !method.is_empty() => method.to_string_lossy(),
        _ => return refusal(id, INVALID_REQUEST),
    };
    if method == "notifications/initialized" {
        let headers = ResponseHeaderBag::new([("", ""); 0]).map_err(throwable)?;
        return Response::new(None::<&str>, 204, headers).map_err(throwable);
    }
    let context = Context {
        services,
        request,
        user: signed_in(services)?,
    };
    let result = match &*method {
        "initialize" => Ok(initialize()),
        "ping" => Ok(PhpArray::new()),
        "tools/list" => context.list(),
        "tools/call" => Ok(context.call(message.get(&Key::from("params")))),
        _ => return refusal(id, UNKNOWN_METHOD),
    };
    match result {
        Ok(result) => json(id, "result", result),
        Err(error) => {
            let error = exception(&error);
            tracing::error!(%error, "a request to the MCP server failed");
            refusal(id, INTERNAL_ERROR)
        }
    }
}
