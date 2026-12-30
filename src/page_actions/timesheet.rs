//! `src/EventSubscriber/Actions/TimesheetsSubscriber.php` and
//! `TimesheetSubscriber.php`, and the same for the records of all users in
//! `TimesheetsTeamSubscriber.php` and `TimesheetTeamSubscriber.php`.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::doctrine::entity::{id, read};
use crate::export;

/// `TimesheetsSubscriber`: the buttons of the own records.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_own_timesheet")? {
        actions.add_create(context.path("timesheet_create", PhpArray::new())?);
    }
    if context.can("export_own_timesheet")? {
        add_export(context, &mut actions, "timesheet_export")?;
    }
    Ok(actions)
}

/// `TimesheetsTeamSubscriber`: the buttons of the records of all users.
pub(super) fn team_list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_other_timesheet")? {
        let url = |route| context.path(route, PhpArray::new());
        let create = php_array![
            "title" => "create",
            "url" => url("admin_timesheet_create")?,
            "class" => "create-ts modal-ajax-form",
        ];
        actions.add("create", create);
        let many = php_array![
            "title" => "create-timesheet-multiuser",
            "url" => url("admin_timesheet_create_multiuser")?,
            "class" => "create-ts-mu modal-ajax-form",
            "icon" => "fas fa-user-plus",
        ];
        actions.add("multi-user", many);
    }
    if context.can("export_other_timesheet")? {
        add_export(context, &mut actions, "admin_timesheet_export")?;
    }
    Ok(actions)
}

/// The menu with the formats of the export.
fn add_export(context: &Context<'_>, actions: &mut Actions, route: &str) -> Result<(), Error> {
    let mut children = PhpArray::new();
    for exporter in export::timesheet_exporters(context.database)? {
        let parameters = php_array!["exporter" => exporter.id.as_str()];
        let action = php_array![
            "url" => context.path(route, parameters)?,
            "class" => "toolbar-action",
            "title" => exporter.title.as_str(),
        ];
        children.insert(
            Key::from_bytes(exporter.id.as_bytes()),
            Value::Array(action),
        );
    }
    actions.add("export", submenu(children));
    Ok(())
}

/// The attributes of a button that calls the API.
fn api_attributes<const N: usize>(attributes: [(&str, Value); N]) -> PhpArray {
    PhpArray::from_iter(attributes)
}

/// `TimesheetSubscriber`: the buttons of an own record.
pub(super) fn entity(context: &Context<'_>, record: &Object) -> Result<Actions, Error> {
    record_actions(context, record, "timesheet_edit", "timesheet_duplicate")
}

/// `TimesheetTeamSubscriber`: the buttons of a record in the list of all
/// users. The forms of that list need other permissions, so an own record can
/// have the other forms.
pub(super) fn team_entity(context: &Context<'_>, record: &Object) -> Result<Actions, Error> {
    let edit = if context.can("edit_other_timesheet")? {
        "admin_timesheet_edit"
    } else {
        "timesheet_edit"
    };
    let duplicate = if context.can("create_other_timesheet")? {
        "admin_timesheet_duplicate"
    } else {
        "timesheet_duplicate"
    };
    record_actions(context, record, edit, duplicate)
}

/// `timesheetActions($event, $routeEdit, $routeDuplicate)`.
fn record_actions(
    context: &Context<'_>,
    record: &Object,
    edit_route: &str,
    duplicate_route: &str,
) -> Result<Actions, Error> {
    let subject = Value::Object(Object::clone(record));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let id = id(record)?;
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    let is_running = read(record, "end")?.is_null();
    let modal = context.form_class("edit");

    let mut actions = Actions::default();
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
        actions.add("stop", stop);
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
        actions.add("repeat", repeat);
    }
    if is_granted("edit")? {
        let edit = php_array![
            "url" => path(edit_route)?,
            "class" => format!("{modal} dd-ts-edit").trim(),
            "title" => "edit",
        ];
        actions.add("edit", edit);
    }
    if is_granted("duplicate")? {
        let copy = php_array![
            "title" => "copy",
            "url" => path(duplicate_route)?,
            "class" => format!("{modal} dd-ts-duplicate"),
        ];
        actions.add("copy", copy);
    }
    if !actions.items.is_empty() {
        actions.add_divider();
    }
    let has_reload = context.is_index() || context.view == "calendar";
    if has_reload && is_granted("delete")? {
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
        actions.add("trash", trash);
    }
    Ok(actions)
}
