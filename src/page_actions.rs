//! `src/Event/PageActionsEvent.php` and `src/EventSubscriber/Actions/*.php`:
//! the buttons of a page and of a record.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_routing::url_generator::ReferenceType;
use twig::Error;

use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read};
use crate::export;
use crate::routing::Router;

/// What the buttons depend on.
pub struct Context<'a> {
    /// Gives if the user has a permission for a subject.
    pub is_granted: &'a dyn Fn(&str, &Value) -> Result<bool, Error>,
    pub router: &'a Router,
    pub database: &'a RequestDatabase,
    /// The buttons are for a list, not for the page of a record.
    pub is_index: bool,
}

impl Context<'_> {
    /// `path($route, $parameters)`.
    fn path(&self, route: &str, parameters: PhpArray) -> Result<Value, Error> {
        let path = self
            .router
            .generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath)
            .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        Ok(Value::String(path))
    }

    fn can(&self, permission: &str) -> Result<bool, Error> {
        (self.is_granted)(permission, &Value::Null)
    }
}

/// The buttons with a name, as the templates read them.
///
/// # Errors
///
/// What a voter, a route or the database reports, or the name is not known.
pub fn actions(context: &Context<'_>, name: &str, payload: &PhpArray) -> Result<PhpArray, Error> {
    let actions = match name {
        "timesheets" => timesheets(context)?,
        "timesheet" => {
            let record = payload.get(&Key::from("timesheet"));
            let record = record.and_then(Value::as_object);
            let record = record.ok_or_else(|| Error::logic("The buttons need a record."))?;
            timesheet(context, record)?
        }
        _ => {
            let message = format!("The buttons of \"{name}\" are not ported.");
            return Err(Error::logic(message));
        }
    };
    Ok(in_order(actions))
}

/// `getActions()`: the help and the deletion are the last ones.
fn in_order(mut actions: PhpArray) -> PhpArray {
    for name in ["help", "trash"] {
        if let Some(action) = actions.remove(&Key::from(name)) {
            actions.insert(name, action);
        }
    }
    actions
}

/// `TimesheetsSubscriber`: the buttons of the own records.
fn timesheets(context: &Context<'_>) -> Result<PhpArray, Error> {
    let mut actions = PhpArray::new();
    if context.can("create_own_timesheet")? {
        let create = php_array![
            "url" => context.path("timesheet_create", PhpArray::new())?,
            "class" => "modal-ajax-form",
            "title" => "create",
            "accesskey" => "a",
        ];
        actions.insert("create", Value::Array(create));
    }
    if context.can("export_own_timesheet")? {
        let mut children = PhpArray::new();
        for exporter in export::timesheet_exporters(context.database)? {
            let parameters = php_array!["exporter" => exporter.id.as_str()];
            let action = php_array![
                "url" => context.path("timesheet_export", parameters)?,
                "class" => "toolbar-action",
                "title" => exporter.title.as_str(),
            ];
            children.insert(
                Key::from_bytes(exporter.id.as_bytes()),
                Value::Array(action),
            );
        }
        actions.insert("export", Value::Array(php_array!["children" => children]));
    }
    Ok(actions)
}

/// The attributes of a button that calls the API.
fn api_attributes<const N: usize>(attributes: [(&str, Value); N]) -> PhpArray {
    PhpArray::from_iter(attributes)
}

/// `TimesheetSubscriber`: the buttons of an own record.
fn timesheet(context: &Context<'_>, record: &Object) -> Result<PhpArray, Error> {
    let subject = Value::Object(Object::clone(record));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let id = id(record)?;
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    let is_running = read(record, "end")?.is_null();
    let modal = if context.is_index {
        "modal-ajax-form"
    } else {
        ""
    };

    let mut actions = PhpArray::new();
    if is_running && is_granted("stop")? {
        let attributes = api_attributes([
            (
                "data-event",
                "kimai.timesheetStop kimai.timesheetUpdate".into(),
            ),
            ("data-href", path("stop_timesheet")?),
            ("data-method", "PATCH".into()),
            ("data-msg-error", "timesheet.stop.error".into()),
            ("data-msg-success", "timesheet.stop.success".into()),
        ]);
        let stop = php_array![
            "url" => "#",
            "class" => "api-link dd-ts-stop",
            "attr" => attributes,
        ];
        actions.insert("stop", Value::Array(stop));
    }
    if !is_running && is_granted("start")? {
        let attributes = api_attributes([
            ("data-payload", "{\"copy\": \"all\"}".into()),
            (
                "data-event",
                "kimai.timesheetStart kimai.timesheetUpdate".into(),
            ),
            ("data-href", path("restart_timesheet")?),
            ("data-method", "PATCH".into()),
            ("data-msg-error", "timesheet.start.error".into()),
            ("data-msg-success", "timesheet.start.success".into()),
        ]);
        let repeat = php_array![
            "title" => "repeat",
            "url" => "#",
            "class" => "api-link dd-ts-repeat",
            "attr" => attributes,
        ];
        actions.insert("repeat", Value::Array(repeat));
    }
    if is_granted("edit")? {
        let edit = php_array![
            "url" => path("timesheet_edit")?,
            "class" => format!("{modal} dd-ts-edit").trim(),
            "title" => "edit",
        ];
        actions.insert("edit", Value::Array(edit));
    }
    if is_granted("duplicate")? {
        let copy = php_array![
            "title" => "copy",
            "url" => path("timesheet_duplicate")?,
            "class" => format!("{modal} dd-ts-duplicate"),
        ];
        actions.insert("copy", Value::Array(copy));
    }
    if !actions.is_empty() {
        actions.insert("divider0", Value::Null);
    }
    if context.is_index && is_granted("delete")? {
        let attributes = api_attributes([
            ("data-event", "kimai.timesheetDelete".into()),
            ("data-method", "DELETE".into()),
            ("data-question", "confirm.delete".into()),
            ("data-msg-error", "action.delete.error".into()),
            ("data-msg-success", "action.delete.success".into()),
        ]);
        let trash = php_array![
            "url" => path("delete_timesheet")?,
            "class" => "api-link text-red dd-ts-trash",
            "attr" => attributes,
        ];
        actions.insert("trash", Value::Array(trash));
    }
    Ok(actions)
}
