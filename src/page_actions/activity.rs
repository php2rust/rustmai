//! `src/EventSubscriber/Actions/ActivitiesSubscriber.php` and
//! `ActivitySubscriber.php`.

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::doctrine::entity::{id, read, related};

/// `ActivitiesSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_activity")? {
        actions.add_create(context.path("admin_activity_create", PhpArray::new())?);
    }
    actions.add_quick_export(context.path("activity_export", PhpArray::new())?);
    Ok(actions)
}

/// The menu with the records of the activity.
fn filters(
    context: &Context<'_>,
    activity: i64,
    project: Option<&Object>,
) -> Result<PhpArray, Error> {
    let mut query = php_array!["activities[]" => activity];
    if let Some(project) = project {
        if let Some(customer) = related(project, "customer")? {
            query.insert("customers[]", id(&customer)?.into());
        }
        query.insert("projects[]", id(project)?.into());
    }
    let url = context.path("admin_timesheet", query)?;
    let records = php_array!["title" => "timesheet.filter", "url" => url];
    Ok(php_array!["timesheet" => records])
}

/// The button to start a record with the activity. It uses the first form
/// that the user can open.
fn create_record(
    context: &Context<'_>,
    activity: i64,
    project: Option<&Object>,
) -> Result<Option<PhpArray>, Error> {
    let route = if context.can("create_other_timesheet")? {
        "admin_timesheet_create"
    } else if context.can("create_own_timesheet")? {
        "timesheet_create"
    } else {
        return Ok(None);
    };
    let mut query = php_array!["activity" => activity];
    if let Some(project) = project {
        query.insert("project", id(project)?.into());
    }
    Ok(Some(php_array![
        "title" => "create-timesheet",
        "icon" => "start",
        "url" => context.path(route, query)?,
        "class" => "modal-ajax-form",
    ]))
}

/// `ActivitySubscriber`: the buttons of an activity.
pub(super) fn entity(context: &Context<'_>, activity: &Object) -> Result<Actions, Error> {
    let subject = Value::Object(Object::clone(activity));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let project = related(activity, "project")?;
    let id = id(activity)?;
    let path = |route: &str| context.path(route, php_array!["id" => id]);

    let mut actions = Actions::default();
    if context.view != "activity_details" && is_granted("view")? {
        let details = php_array!["title" => "details", "url" => path("activity_details")?];
        actions.add("details", details);
    }
    if is_granted("edit")? {
        actions.add("edit", context.edit(path("admin_activity_edit")?));
    }
    if is_granted("permissions")? {
        let url = path("admin_activity_permissions")?;
        actions.add("permissions", context.permissions(url));
    }
    if !actions.items.is_empty() {
        actions.add_divider();
    }
    if context.can("view_other_timesheet")? {
        let filters = filters(context, id, project.as_ref())?;
        actions.add("filter", submenu(filters));
        actions.add_divider();
    }
    if read(activity, "visible")?.is_truthy()
        && let Some(create) = create_record(context, id, project.as_ref())?
    {
        actions.add("create-timesheet", create);
    }
    let can_delete = context.is_index() || context.view == "project_details";
    if can_delete && is_granted("delete")? {
        actions.add_delete(path("admin_activity_delete")?);
    }
    Ok(actions)
}
