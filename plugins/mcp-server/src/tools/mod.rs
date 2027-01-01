//! `Mcp/ToolRegistry.php` and `Mcp/ToolInvoker.php`: the tools that an agent
//! can call.

mod creation;
mod lists;
mod timers;

use std::sync::Arc;

use kimai_rs::error::message;
use kimai_rs::repository::query::Viewer;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::json::{
    EncodeFailure, JSON_UNESCAPED_SLASHES, JSON_UNESCAPED_UNICODE, decode_assoc, encode,
};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_http_foundation::request_stack::RequestHandle;

use crate::failure::Failure;
use crate::schema::validate;
use crate::server::{INVALID_PARAMS, RpcError, Stop, given};

/// The names, the descriptions and the arguments of all tools, by their names.
pub(crate) const DEFINITIONS: &str = include_str!("../tools.json");
/// The levels of the JSON.
const DEPTH: usize = 512;

/// The request in which a tool runs.
pub(crate) struct Context<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    user: User,
    pub viewer: Viewer,
}

impl Context<'_> {
    pub(crate) fn manager(&self) -> Result<&Arc<EntityManager>, Thrown> {
        self.services.database.manager()
    }

    /// Stops the tool if the user has no permission.
    fn require(&self, permission: &str, message: &str) -> Result<(), Failure> {
        if self.services.is_granted(permission)? {
            return Ok(());
        }
        Err(Failure::refused(message))
    }
}

/// A tool: it gives its answer for some valid arguments.
type Tool = fn(&Context<'_>, &PhpArray) -> Result<PhpArray, Failure>;

fn tool(name: &str) -> Option<Tool> {
    Some(match name {
        "create_activities" => creation::create_activities,
        "create_customer" => creation::create_customer,
        "create_project" => creation::create_project,
        "get_active_timer" => timers::get_active,
        "get_time_summary" => lists::get_time_summary,
        "list_activities" => lists::list_activities,
        "list_customers" => lists::list_customers,
        "list_projects" => lists::list_projects,
        "list_timesheets" => lists::list_timesheets,
        "setup_workspace" => creation::set_up_workspace,
        "start_timer" => timers::start,
        "stop_timer" => timers::stop,
        "update_active_timer" => timers::update_active,
        _ => return None,
    })
}

/// `(string) $value`.
pub(crate) fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// A text of the arguments, if there is one.
fn text_of(arguments: &PhpArray, name: &str) -> Option<String> {
    given(arguments, name).map(text)
}

/// The texts of a list, without the blanks around them and without the empty
/// ones.
fn texts_of(values: &Value) -> Vec<String> {
    let values = values.as_array().into_iter().flat_map(PhpArray::values);
    let blanks = [' ', '\t', '\n', '\r', '\0', '\u{b}'];
    let texts = values.map(|value| text(value).trim_matches(blanks).to_owned());
    texts.filter(|text| !text.is_empty()).collect()
}

/// A number of things as PHP has it.
fn number(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// `ToolResult::success($data)`: the data as a text and as JSON.
fn success(data: PhpArray) -> Result<PhpArray, Thrown> {
    let data = Value::Array(data);
    let flags = JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE;
    let json = match encode(&data, flags, DEPTH) {
        Ok(encoded) => encoded.json.unwrap_or_else(|| "{}".into()),
        Err(EncodeFailure::Json { .. }) => "{}".into(),
        Err(EncodeFailure::Thrown(thrown)) => return Err(thrown),
    };
    Ok(php_array![
        "content" => php_array![php_array!["type" => "text", "text" => json]],
        "structuredContent" => data,
        "isError" => false,
    ])
}

/// `ToolResult::error($message)`.
fn error(message: String) -> PhpArray {
    php_array![
        "content" => php_array![php_array!["type" => "text", "text" => message]],
        "isError" => true,
    ]
}

/// The definition of a tool.
fn definition(name: &str) -> Result<Option<PhpArray>, Stop> {
    let tools = decode_assoc(DEFINITIONS.as_bytes(), DEPTH, false);
    let tools = tools.map_err(|error| message(error.message()))?;
    let tools = tools.as_array().into_iter().flat_map(PhpArray::values);
    let mut tools = tools.filter_map(Value::as_array);
    let tool = tools.find(|tool| tool.get(&Key::from("name")).map(text).as_deref() == Some(name));
    Ok(tool.cloned())
}

/// `invoke($name, $arguments)`.
///
/// # Errors
///
/// There is no such tool, or its arguments are not valid.
pub(crate) fn call(
    services: &Services,
    request: &RequestHandle,
    name: &str,
    arguments: &PhpArray,
) -> Result<PhpArray, Stop> {
    let (Some(tool), Some(definition)) = (tool(name), definition(name)?) else {
        let message = format!("Unknown tool: {name}");
        return Err(RpcError::new(INVALID_PARAMS, message).into());
    };
    validate(&definition, arguments)?;
    let Some(user) = services.current_user()? else {
        let message = "No authenticated Kimai user for this request.";
        return Ok(error(message.to_owned()));
    };
    let context = Context {
        services,
        request,
        viewer: services.viewer(&user)?,
        user,
    };
    let result = tool(&context, arguments).and_then(|data| Ok(success(data)?));
    Ok(result.unwrap_or_else(|failure| match failure {
        Failure::Refused(message) => error(message),
        Failure::Broken(reason) => {
            tracing::error!("MCP tool {name} failed: {reason}");
            error(format!("The tool \"{name}\" failed: {reason}"))
        }
    }))
}
