//! `Mcp/Server.php`: the methods of the protocol, without knowledge of the
//! tools.

use std::sync::Arc;

use kimai_rs::error::message;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::json::decode_object;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::tools;

/// `ErrorCode` of JSON-RPC.
pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const INVALID_PARAMS: i64 = -32602;

const SERVER_NAME: &str = "kimai-mcp";
/// `SUPPORTED_PROTOCOL_VERSIONS`, the latest one first.
pub(crate) const PROTOCOL_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
/// What an agent reads before it uses the tools.
const INSTRUCTIONS: &str = include_str!("instructions.txt");
/// The levels of `tools.json`.
const DEPTH: usize = 512;

/// `JsonRpcException`: the message is wrong, so that no tool ran.
pub(crate) struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    pub(crate) fn new(code: i64, message: impl Into<String>) -> Self {
        let message = message.into();
        Self { code, message }
    }

    /// The answer to the message with this id.
    pub(crate) fn answer_to(self, id: Value) -> PhpArray {
        php_array![
            "jsonrpc" => "2.0",
            "id" => id,
            "error" => php_array!["code" => self.code, "message" => self.message],
        ]
    }
}

/// Why there is no result.
pub(crate) enum Stop {
    Rpc(RpcError),
    /// The server itself has an error.
    Broken(Throwable),
}

impl From<RpcError> for Stop {
    fn from(error: RpcError) -> Self {
        Self::Rpc(error)
    }
}

impl From<Throwable> for Stop {
    fn from(error: Throwable) -> Self {
        Self::Broken(error)
    }
}

/// `supportsProtocolVersion($version)`.
pub(crate) fn supports_protocol_version(version: &str) -> bool {
    PROTOCOL_VERSIONS.contains(&version)
}

/// A value that is neither missing nor null.
pub(crate) fn given<'a>(values: &'a PhpArray, name: &str) -> Option<&'a Value> {
    let value = values.get(&Key::from(name));
    value.filter(|value| !matches!(value, Value::Null))
}

/// A text that is not empty.
fn filled_text(values: &PhpArray, name: &str) -> Option<String> {
    match given(values, name) {
        Some(Value::String(text)) if !text.is_empty() => Some(text.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// An object below a name; an empty one if there is none. An empty list
/// cannot be told from an empty object.
fn object(values: &PhpArray, name: &str) -> Result<PhpArray, RpcError> {
    match given(values, name) {
        None => Ok(PhpArray::new()),
        Some(Value::Array(object)) if object.is_empty() || !object.is_list() => Ok(object.clone()),
        Some(_) => {
            let message = format!("The \"{name}\" member must be an object.");
            Err(RpcError::new(INVALID_PARAMS, message))
        }
    }
}

/// `handle($message)`: the answer, or none for a notification.
///
/// # Errors
///
/// The server has an error that is not for the agent.
pub(crate) fn handle(
    services: &Arc<Services>,
    request: &RequestHandle,
    message: &PhpArray,
) -> Result<Option<PhpArray>, Throwable> {
    let Some(id) = message.get(&Key::from("id")) else {
        return Ok(None);
    };
    match result_of(services, request, message) {
        Ok(result) => {
            let answer = php_array!["jsonrpc" => "2.0", "id" => id.clone(), "result" => result];
            Ok(Some(answer))
        }
        Err(Stop::Rpc(error)) => Ok(Some(error.answer_to(id.clone()))),
        Err(Stop::Broken(error)) => Err(error),
    }
}

fn result_of(
    services: &Arc<Services>,
    request: &RequestHandle,
    message: &PhpArray,
) -> Result<PhpArray, Stop> {
    if filled_text(message, "jsonrpc").as_deref() != Some("2.0") {
        let message = "Missing or invalid \"jsonrpc\" member, expected \"2.0\".";
        return Err(RpcError::new(INVALID_REQUEST, message).into());
    }
    let Some(method) = filled_text(message, "method") else {
        let message = "Missing or invalid \"method\" member.";
        return Err(RpcError::new(INVALID_REQUEST, message).into());
    };
    let parameters = object(message, "params")?;
    match method.as_str() {
        "initialize" => Ok(initialize(&parameters)),
        "ping" => Ok(PhpArray::new()),
        "tools/list" => list_tools(&parameters),
        "tools/call" => {
            let Some(name) = filled_text(&parameters, "name") else {
                let message = "Missing tool name in \"params.name\".";
                return Err(RpcError::new(INVALID_PARAMS, message).into());
            };
            let arguments = object(&parameters, "arguments")?;
            tools::call(services, request, &name, &arguments)
        }
        _ => {
            let message = format!("Unknown method: {method}");
            Err(RpcError::new(METHOD_NOT_FOUND, message).into())
        }
    }
}

/// `initialize($params)`.
fn initialize(parameters: &PhpArray) -> PhpArray {
    let requested = filled_text(parameters, "protocolVersion");
    let version = requested.filter(|version| supports_protocol_version(version));
    php_array![
        "protocolVersion" => version.unwrap_or_else(|| PROTOCOL_VERSIONS[0].to_owned()),
        "capabilities" => php_array!["tools" => php_array!["listChanged" => false]],
        "serverInfo" => php_array![
            "name" => SERVER_NAME,
            "version" => env!("CARGO_PKG_VERSION"),
        ],
        "instructions" => INSTRUCTIONS.trim_end(),
    ]
}

/// `listTools($params)`: all tools are on one page, so that each cursor is
/// wrong.
fn list_tools(parameters: &PhpArray) -> Result<PhpArray, Stop> {
    if given(parameters, "cursor").is_some() {
        let message = "Invalid cursor: this server returns every tool in one page and never \
                       issues a nextCursor, so no cursor value is valid.";
        return Err(RpcError::new(INVALID_PARAMS, message).into());
    }
    // A tool without arguments has an empty object there, and not a list.
    let tools = decode_object(tools::DEFINITIONS.as_bytes(), DEPTH, false);
    let tools = tools.map_err(|error| message(error.message()))?;
    Ok(php_array!["tools" => tools])
}
