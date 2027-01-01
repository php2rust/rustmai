//! `Controller/McpController.php`: the 36 tools, what they return and who can
//! use them.

mod arguments;
mod lists;
mod output;
mod records;
mod times;

use std::time::Instant;

use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::error::exception;
use kimai_rs::services::Services;
use kimai_rs::timesheet::service::Error;
use kimai_rs::user::external::load;
use kimai_rs::user::{User, roles_of};
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::json::decode_object;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use self::arguments::Arguments;
use self::lists::Shape;
use crate::audit::{self, Call};
use crate::oauth::trim;

/// The tools with their schemas, as the original makes them.
const DEFINITIONS: &str = include_str!("../tools.json");
/// The levels of `tools.json`.
const DEPTH: usize = 512;
const INTERNAL: &str = "The tool request failed due to an internal error.";

/// What the agent and the log get for an error.
pub(crate) enum Stop {
    /// `InvalidArgumentException`.
    Argument(String),
    /// `RuntimeException`. The agent sees only some of its messages.
    Runtime(String),
    Other(Throwable),
}

impl From<Throwable> for Stop {
    fn from(error: Throwable) -> Self {
        Self::Other(error)
    }
}

impl From<Thrown> for Stop {
    fn from(error: Thrown) -> Self {
        Self::Other(kimai_rs::error::throwable(error))
    }
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        match error {
            Error::Other(error) => error.into(),
            error => Self::Runtime(error.message()),
        }
    }
}

impl From<SaveError> for Stop {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Invalid(_) => Self::Runtime("Validation Failed".to_owned()),
            SaveError::Other(error) => error.into(),
        }
    }
}

type Done = Result<PhpArray, Stop>;

/// Who calls a tool.
pub(crate) struct Context<'a> {
    pub services: &'a Services,
    pub request: &'a RequestHandle,
    pub user: User,
}

impl Context<'_> {
    fn manager(&self) -> Result<&EntityManager, Thrown> {
        Ok(self.services.database.manager()?)
    }

    /// `isGranted($permission)`.
    fn may(&self, permission: &str) -> Result<bool, Throwable> {
        self.services.is_granted(permission)
    }

    /// One of the permissions is enough.
    fn may_any<const N: usize>(&self, permissions: [&str; N]) -> Result<bool, Throwable> {
        for permission in permissions {
            if self.may(permission)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `isGranted('listing', $name)`.
    fn lists(&self, name: &str) -> Result<bool, Throwable> {
        self.services.is_granted_on("listing", &name.into())
    }

    /// The error of a user without a permission.
    #[expect(clippy::unused_self, reason = "It reads like the other checks.")]
    fn needs(&self, is_granted: bool, message: &str) -> Result<(), Stop> {
        if is_granted {
            Ok(())
        } else {
            Err(Stop::Runtime(format!("Forbidden: {message}")))
        }
    }

    /// The user has a permission for a record.
    fn needs_on(&self, attribute: &str, entity: &Object, message: &str) -> Result<(), Stop> {
        let subject = Value::Object(entity.clone());
        let is_granted = self.services.is_granted_on(attribute, &subject)?;
        self.needs(is_granted, message)
    }

    fn dates(&self) -> Result<DateTimeFactory, Thrown> {
        DateTimeFactory::for_user(&self.user)
    }

    /// `$repository->find($id)`, and the error for an unknown id.
    fn find(&self, class: &str, name: &str, id: i64) -> Result<Object, Stop> {
        let found = run_now(self.manager()?.find(class, Value::Int(id)))?;
        found.ok_or_else(|| Stop::Argument(format!("Unknown {name} ID: {id}")))
    }

    /// `isToolAdvertised($name)`.
    fn is_advertised(&self, name: &str) -> Result<bool, Throwable> {
        let name = name.strip_prefix("kimai.").unwrap_or_default();
        let own_or_other = |action: &str| {
            let permissions = ["own", "other"].map(|whose| format!("{action}_{whose}_timesheet"));
            self.may_any([&permissions[0], &permissions[1]])
        };
        Ok(match name {
            "list_active_timesheets" | "list_my_times" | "list_recent_timesheets" => {
                self.may("view_own_timesheet")?
            }
            "list_all_times" => self.may("view_other_timesheet")?,
            "list_tags" | "get_tag" | "lookup_tags" => self.may("view_tag")?,
            "create_tag" => self.may_any(["manage_tag", "create_tag"])?,
            "list_customers" | "lookup_customers" | "get_customer" => self.lists("customer")?,
            "list_projects" | "lookup_projects" | "get_project" => self.lists("project")?,
            "list_activities" | "lookup_activities" | "get_activity" => self.lists("activity")?,
            "delete_tag" | "create_customer" | "create_project" | "create_activity" => {
                self.may(name)?
            }
            "update_customer" => self.lists("customer")? || self.may("edit_customer")?,
            "update_project" => self.lists("project")? || self.may("edit_project")?,
            "update_activity" => self.lists("activity")? || self.may("edit_activity")?,
            "delete_customer" => self.lists("customer")? || self.may(name)?,
            "delete_project" => self.lists("project")? || self.may(name)?,
            "delete_activity" => self.lists("activity")? || self.may(name)?,
            "get_timesheet" | "stop_timesheet" => own_or_other("view")?,
            "create_timesheet" => own_or_other("create")?,
            "update_timesheet" => own_or_other("edit")?,
            "delete_timesheet" => own_or_other("delete")?,
            "restart_timesheet" => own_or_other("start")? && self.may("create_own_timesheet")?,
            "duplicate_timesheet" => own_or_other("edit")? && self.may("create_own_timesheet")?,
            "toggle_timesheet_export" => own_or_other("edit_export")?,
            _ => true,
        })
    }

    /// Runs a tool.
    fn run(&self, name: &str, arguments: Arguments<'_>) -> Done {
        let unknown = || Stop::Argument(format!("Unknown tool: {name}"));
        if !self.is_advertised(name)? {
            return Err(unknown());
        }
        match name.strip_prefix("kimai.").ok_or_else(unknown)? {
            "get_me" => self.me(),
            "list_active_timesheets" => self.active_times(),
            "list_recent_timesheets" => self.recent_times(arguments),
            "list_my_times" => self.my_times(arguments),
            "list_all_times" => self.all_times(arguments),
            "list_customers" => self.customers(arguments, Shape::List),
            "list_projects" => self.projects(arguments, Shape::List),
            "list_activities" => self.activities(arguments, Shape::List),
            "list_tags" => self.tags(arguments, Shape::List),
            "lookup_customers" => self.customers(arguments, Shape::Matches),
            "lookup_projects" => self.projects(arguments, Shape::Matches),
            "lookup_activities" => self.activities(arguments, Shape::Matches),
            "lookup_tags" => self.tags(arguments, Shape::Matches),
            "get_customer" => self.customer(arguments),
            "create_customer" => self.create_customer(arguments),
            "update_customer" => self.update_customer(arguments),
            "delete_customer" => self.delete_customer(arguments),
            "get_project" => self.project(arguments),
            "create_project" => self.create_project(arguments),
            "update_project" => self.update_project(arguments),
            "delete_project" => self.delete_project(arguments),
            "get_activity" => self.activity(arguments),
            "create_activity" => self.create_activity(arguments),
            "update_activity" => self.update_activity(arguments),
            "delete_activity" => self.delete_activity(arguments),
            "get_tag" => self.tag(arguments),
            "create_tag" => self.create_tag(arguments),
            "delete_tag" => self.delete_tag(arguments),
            "get_timesheet" => self.timesheet(arguments),
            "create_timesheet" => self.create_timesheet(arguments),
            "update_timesheet" => self.update_timesheet(arguments),
            "delete_timesheet" => self.delete_timesheet(arguments),
            "stop_timesheet" => self.stop_timesheet(arguments),
            "restart_timesheet" => self.restart_timesheet(arguments),
            "duplicate_timesheet" => self.duplicate_timesheet(arguments),
            "toggle_timesheet_export" => self.toggle_export(arguments),
            _ => Err(unknown()),
        }
    }

    /// `toolGetMe()`.
    fn me(&self) -> Done {
        let user = &self.user;
        let entity = load(&self.services.database, user)?;
        let roles = entity.as_ref().map_or_else(|| Ok(Vec::new()), roles_of)?;
        Ok(php_array![
            "id" => user.id(),
            "username" => user.username(),
            "display_name" => user.display_name(),
            "timezone" => user.timezone(),
            "roles" => PhpArray::list(roles.into_iter().map(Value::from)),
        ])
    }

    /// `toolsList()`.
    pub(crate) fn list(&self) -> Result<PhpArray, Throwable> {
        let all = decode_object(DEFINITIONS.as_bytes(), DEPTH, false);
        let Value::Array(all) = all.map_err(kimai_rs::error::throwable)? else {
            return Ok(PhpArray::new());
        };
        let mut tools = Vec::new();
        for tool in all.values() {
            let name = part(tool, "name").and_then(|name| kimai_rs::doctrine::entity::text(&name));
            let name = name.unwrap_or_default();
            if !self.is_advertised(&name)? {
                continue;
            }
            if name == "kimai.create_timesheet" && self.must_name_user()? {
                tools.push(with_user(tool));
            } else {
                tools.push(tool.clone());
            }
        }
        Ok(php_array!["tools" => PhpArray::list(tools)])
    }

    /// `requiresUserIdForCreateTimesheet()`: the user can create records only
    /// for other users.
    fn must_name_user(&self) -> Result<bool, Throwable> {
        Ok(!self.may("create_own_timesheet")? && self.may("create_other_timesheet")?)
    }

    /// `toolsCall($params)`.
    pub(crate) fn call(&self, parameters: Option<&Value>) -> PhpArray {
        let parameters = match parameters {
            None | Some(Value::Null) => &PhpArray::new(),
            Some(Value::Array(parameters)) => parameters,
            Some(_) => {
                return refusal("Invalid params for tools/call, expected object.", None);
            }
        };
        let name = match parameters.get(&Key::from("name")) {
            Some(Value::String(name)) if !name.is_empty() => name.to_string_lossy().into_owned(),
            _ => return refusal("Missing tool name.", None),
        };
        let arguments = match parameters.get(&Key::from("arguments")) {
            None | Some(Value::Null) => &PhpArray::new(),
            Some(Value::Array(arguments)) => arguments,
            Some(_) => return refusal("Invalid tool arguments, expected object.", None),
        };
        let started = Instant::now();
        let result = self.run(&name, Arguments(arguments));
        let error = match &result {
            Ok(_) => None,
            Err(Stop::Argument(message) | Stop::Runtime(message)) => Some(message.clone()),
            Err(Stop::Other(error)) => {
                let error = exception(error);
                tracing::error!(tool = name, %error, "a tool of the MCP server failed");
                Some(format!("internal error: {}", error.class))
            }
        };
        audit::record(
            self,
            &Call {
                tool: &name,
                arguments,
                error: error.as_deref(),
                duration: started.elapsed(),
            },
        );
        match result {
            Ok(data) => php_array![
                "content" => content("OK"),
                "structuredContent" => data,
            ],
            Err(Stop::Argument(message)) => refusal_of(&name, &message),
            Err(Stop::Runtime(message)) if is_safe(&message) => refusal_of(&name, &message),
            Err(_) => refusal(INTERNAL, None),
        }
    }
}

/// A member of a JSON object.
fn part(object: &Value, name: &str) -> Option<Value> {
    object
        .as_object()?
        .properties()
        .get(&Key::from(name))
        .cloned()
}

/// The object with another value for a member.
fn replaced(object: &Value, name: &str, value: Value) -> Value {
    let mut members = object
        .as_object()
        .map_or_else(PhpArray::new, |object| object.properties());
    members.insert(name, value);
    StdClass::object(members)
}

/// The tool `kimai.create_timesheet` with the rule that the user must be there.
fn with_user(tool: &Value) -> Value {
    let Some(schema) = part(tool, "inputSchema") else {
        return tool.clone();
    };
    let one = |name: &str| {
        let names = PhpArray::list([Value::from(name)]);
        Value::from(php_array!["required" => names])
    };
    let rule = php_array!["anyOf" => PhpArray::list(["user_id", "userId"].map(one))];
    let rules = match part(&schema, "allOf") {
        Some(Value::Array(rules)) => rules,
        _ => PhpArray::new(),
    };
    let rules = rules.values().cloned().chain([rule.into()]);
    let schema = replaced(&schema, "allOf", PhpArray::list(rules).into());
    replaced(tool, "inputSchema", schema)
}

fn content(text: &str) -> PhpArray {
    PhpArray::list([php_array!["type" => "text", "text" => text].into()])
}

/// `toolError($message, $hint)`.
fn refusal(message: &str, hint: Option<&str>) -> PhpArray {
    let hint = hint.map(|hint| format!("\nNext step: {hint}"));
    let text = format!("{message}{}", hint.unwrap_or_default());
    php_array!["isError" => true, "content" => content(&text)]
}

/// `toolErrorFromException($toolName, $ex)`.
fn refusal_of(tool: &str, message: &str) -> PhpArray {
    let message = trim(message);
    if message.is_empty() {
        return refusal("The tool request failed.", None);
    }
    refusal(message, hint(tool, message))
}

/// `buildToolErrorHint($toolName, $message)`.
fn hint(tool: &str, message: &str) -> Option<&'static str> {
    let message = message.to_ascii_lowercase();
    let has = |text| message.contains(text);
    Some(if has("unknown customer id") {
        "run `kimai.lookup_customers` with a name/term, then retry with the returned `id`."
    } else if has("unknown project id") {
        "run `kimai.lookup_projects` with a name/term, then retry with the returned `id`."
    } else if has("unknown activity id") {
        "run `kimai.lookup_activities` with a name/term, then retry with the returned `id`."
    } else if has("unknown tag id") {
        "run `kimai.lookup_tags` with a name/term, then retry with the returned `id`."
    } else if has("unknown timesheet id") {
        if tool.contains("all_") || tool.contains("team") {
            "run `kimai.list_all_times` with filters to find the correct timesheet ID."
        } else {
            "run `kimai.list_my_times` (or `kimai.list_all_times` if needed) to find the timesheet ID."
        }
    } else if has("argument \"id\" must be a positive integer") {
        "resolve the target ID first with the corresponding `kimai.lookup_*` or list tool."
    } else if has("forbidden") {
        "verify the user role permissions for this action, or use a read-only/list tool instead."
    } else if has("required") {
        "check the tool schema in `tools/list` and provide all required fields."
    } else {
        return None;
    })
}

/// `isSafeRuntimeToolErrorMessage($message)`.
fn is_safe(message: &str) -> bool {
    let message = trim(message);
    let safe = [
        "Forbidden",
        "Cannot duplicate",
        "Current tracking mode does not allow",
        "Unauthenticated user.",
    ];
    safe.iter().any(|start| message.starts_with(start))
}
