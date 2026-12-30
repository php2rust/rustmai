//! `src/EventSubscriber/Actions/ProjectsSubscriber.php` and
//! `ProjectSubscriber.php`.

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::doctrine::entity::{id, read, related};

/// `ProjectsSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_project")? {
        actions.add_create(context.path("admin_project_create", PhpArray::new())?);
    }
    actions.add_quick_export(context.path("project_export", PhpArray::new())?);
    Ok(actions)
}

/// The lists that show only the data of one project.
fn filters(
    context: &Context<'_>,
    customer: i64,
    project: i64,
    dates: &Value,
) -> Result<PhpArray, Error> {
    let mut filters = PhpArray::new();
    let mut add = |name: &str, title: &str, route: &str, others: PhpArray| {
        let mut query = php_array!["customers[]" => customer, "projects[]" => project];
        for (key, value) in others.iter() {
            query.insert(key.clone(), value.clone());
        }
        let url = context.path(route, query)?;
        filters.insert(name, php_array!["title" => title, "url" => url].into());
        Ok::<_, Error>(())
    };
    if context.can("view_activity")? {
        add("activity", "activities", "admin_activity", PhpArray::new())?;
    }
    if context.can("view_other_timesheet")? {
        let query = php_array!["daterange" => dates.clone()];
        add("timesheet", "timesheet.filter", "admin_timesheet", query)?;
    }
    if context.can("create_export")? {
        let query = php_array!["exported" => 1, "daterange" => dates.clone()];
        add("export", "export", "export", query)?;
    }
    Ok(filters)
}

/// The button to copy the project. It uses the API; a page that listens to
/// the event loads itself again.
fn copy(url: Value) -> PhpArray {
    php_array![
        "title" => "copy",
        "url" => url,
        "class" => "api-link",
        "attr" => php_array![
            "data-method" => "POST",
            "data-event" => "kimai.projectDuplicate",
            "data-msg-error" => "action.update.error",
        ],
    ]
}

/// `ProjectSubscriber`: the buttons of a project. `dates` are the days that
/// the page shows, or an empty text.
pub(super) fn entity(
    context: &Context<'_>,
    project: &Object,
    dates: &Value,
) -> Result<Actions, Error> {
    let subject = Value::Object(Object::clone(project));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let mut actions = Actions::default();
    let Some(customer) = related(project, "customer")? else {
        return Ok(actions);
    };
    let id = id(project)?;
    let path = |route: &str| context.path(route, php_array!["id" => id]);

    if context.view != "project_details" && is_granted("view")? {
        let details = php_array!["title" => "details", "url" => path("project_details")?];
        actions.add("details", details);
    }
    if is_granted("edit")? {
        actions.add("edit", context.edit(path("admin_project_edit")?));
    }
    if is_granted("permissions")? {
        let url = path("admin_project_permissions")?;
        actions.add("permissions", context.permissions(url));
    }
    if !actions.items.is_empty() {
        actions.add_divider();
    }

    let filters = filters(context, crate::doctrine::entity::id(&customer)?, id, dates)?;
    if !filters.is_empty() {
        actions.add("filter", submenu(filters));
        actions.add_divider();
    }
    let is_visible = || {
        Ok::<_, Error>(
            read(project, "visible")?.is_truthy() && read(&customer, "visible")?.is_truthy(),
        )
    };
    if context.is_listing() && is_visible()? && context.can("create_activity")? {
        let route = "admin_activity_create_with_project";
        let create = php_array![
            "icon" => "create",
            "url" => context.path(route, php_array!["project" => id])?,
            "class" => "modal-ajax-form",
        ];
        actions.add("create-activity", create);
    }
    if is_granted("edit")? && context.can("create_project")? && context.can("create_activity")? {
        actions.add("copy", copy(path("post_project_duplicate")?));
    }
    let can_delete = context.is_index() || context.view == "customer_details";
    if can_delete && is_granted("delete")? {
        actions.add_delete(path("admin_project_delete")?);
    }
    let can_report = context.view != "project_details_report";
    if can_report && context.can("report:project")? && is_granted("details")? {
        let name = "report_project_details";
        let report = php_array![
            "title" => name,
            "translation_domain" => "reporting",
            "url" => context.path(name, php_array!["project" => id])?,
            "icon" => "reporting",
        ];
        actions.add(name, report);
    }
    Ok(actions)
}
