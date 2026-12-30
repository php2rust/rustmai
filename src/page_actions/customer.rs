//! `src/EventSubscriber/Actions/CustomersSubscriber.php` and
//! `CustomerSubscriber.php`.

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::doctrine::entity::{id, read};

/// `CustomersSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_customer")? {
        actions.add_create(context.path("admin_customer_create", PhpArray::new())?);
    }
    let export = php_array![
        "url" => context.path("customer_export", PhpArray::new())?,
        "class" => "toolbar-action",
        "title" => "export",
    ];
    actions.add("download", export);
    Ok(actions)
}

/// The lists that show only the data of one customer.
fn filters(context: &Context<'_>, id: i64) -> Result<PhpArray, Error> {
    let mut filters = PhpArray::new();
    let mut add = |name: &str, title: &str, route: &str| -> Result<(), Error> {
        let url = context.path(route, php_array!["customers[]" => id])?;
        filters.insert(name, php_array!["title" => title, "url" => url].into());
        Ok(())
    };
    if context.can("view_project")?
        || context.can("view_teamlead_project")?
        || context.can("view_team_project")?
    {
        add("project", "projects", "admin_project")?;
    }
    if context.can("view_activity")? {
        add("activity", "activities", "admin_activity")?;
    }
    if context.can("view_other_timesheet")? {
        add("timesheet", "timesheet.filter", "admin_timesheet")?;
    }
    Ok(filters)
}

/// The reports about one customer.
fn reports(context: &Context<'_>, id: i64) -> Result<PhpArray, Error> {
    let mut reports = PhpArray::new();
    let mut add = |name: &str, route: &str| -> Result<(), Error> {
        let report = php_array![
            "title" => route,
            "url" => context.path(route, php_array!["customer" => id])?,
            "translation_domain" => "reporting",
        ];
        reports.insert(name, report.into());
        Ok(())
    };
    if context.can("report:customer")? && context.can("report:other")? {
        let route = "report_customer_monthly_projects";
        add(route, route)?;
    }
    if context.can("report:project")? && (context.is_granted)("budget_any", &"project".into())? {
        add("daterange_projects", "report_project_daterange")?;
        add("report_project_view", "report_project_view")?;
    }
    Ok(reports)
}

/// `CustomerSubscriber`: the buttons of a customer.
pub(super) fn entity(context: &Context<'_>, customer: &Object) -> Result<Actions, Error> {
    let subject = Value::Object(Object::clone(customer));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let id = id(customer)?;
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    // A page that has the form does not open it in a window.
    let modal = |view: &str| {
        if context.view == view {
            ""
        } else {
            "modal-ajax-form"
        }
    };

    let mut actions = Actions::default();
    if context.view != "customer_details" && is_granted("view")? {
        let details = php_array!["title" => "details", "url" => path("customer_details")?];
        actions.add("details", details);
    }
    if is_granted("edit")? {
        let edit = php_array![
            "url" => path("admin_customer_edit")?,
            "class" => modal("edit"),
            "title" => "edit",
        ];
        actions.add("edit", edit);
    }
    if is_granted("permissions")? {
        let permissions = php_array![
            "title" => "permissions",
            "url" => path("admin_customer_permissions")?,
            "class" => modal("permissions"),
        ];
        actions.add("permissions", permissions);
    }
    let is_list = context.is_index() || context.view == "custom";
    if is_list && read(customer, "visible")?.is_truthy() && context.can("create_project")? {
        let route = "admin_project_create_with_customer";
        let create = php_array![
            "icon" => "create",
            "url" => context.path(route, php_array!["customer" => id])?,
            "class" => "modal-ajax-form",
        ];
        actions.add("create-project", create);
    }
    if !actions.items.is_empty() {
        actions.add_divider();
    }

    let filters = filters(context, id)?;
    if !filters.is_empty() {
        actions.add("filter", submenu(filters));
        actions.add_divider();
    }
    if context.is_index() && is_granted("delete")? {
        let trash = php_array![
            "url" => path("admin_customer_delete")?,
            "class" => "modal-ajax-form text-red",
            "title" => "trash",
        ];
        actions.add("trash", trash);
    }
    let reports = reports(context, id)?;
    if !reports.is_empty() {
        actions.add("report", submenu(reports));
    }
    Ok(actions)
}
