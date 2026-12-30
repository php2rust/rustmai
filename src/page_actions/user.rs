//! `src/EventSubscriber/Actions/PermissionsSubscriber.php`,
//! `UsersSubscriber.php`, `UserSubscriber.php` and `UserFormsSubscriber.php`.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::doctrine::entity::{id_of, read};

/// The forms of a profile: the attribute, the name of the button, the route
/// and the title.
const FORMS: [[&str; 4]; 8] = [
    ["edit", "edit", "user_profile_edit", "profile-stats"],
    [
        "preferences",
        "settings",
        "user_profile_preferences",
        "settings",
    ],
    [
        "password",
        "password",
        "user_profile_password",
        "profile.password",
    ],
    ["2fa", "2fa", "user_profile_2fa", "profile.2fa"],
    [
        "api-token",
        "api-token",
        "user_profile_api_token",
        "profile.api-token",
    ],
    ["teams", "teams", "user_profile_teams", "teams"],
    ["roles", "roles", "user_profile_roles", "profile.roles"],
    [
        "contract",
        "contract",
        "user_profile_contract",
        "work_contract",
    ],
];

/// `PermissionsSubscriber`: the button of the page with the permissions.
pub(super) fn permissions(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("role_permissions")? {
        actions.add_create(context.path("admin_user_roles", PhpArray::new())?);
    }
    Ok(actions)
}

/// Adds the links to three reports.
fn add_reports(
    context: &Context<'_>,
    links: &mut PhpArray,
    routes: [&str; 3],
    parameters: &PhpArray,
) -> Result<(), Error> {
    for (name, route) in ["weekly", "monthly", "yearly"].into_iter().zip(routes) {
        let report = php_array![
            "url" => context.path(route, parameters.clone())?,
            "translation_domain" => "reporting",
            "title" => route,
        ];
        links.insert(name, report.into());
    }
    Ok(())
}

/// `UsersSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_user")? {
        actions.add_create(context.path("admin_user_create", PhpArray::new())?);
    }
    actions.add_quick_export(context.path("user_export", PhpArray::new())?);
    if context.can("report:other")? {
        let routes = [
            "report_weekly_users",
            "report_monthly_users",
            "report_yearly_users",
        ];
        let mut reports = PhpArray::new();
        add_reports(context, &mut reports, routes, &PhpArray::new())?;
        actions.add("report", submenu(reports));
    }
    Ok(actions)
}

/// `UserFormsSubscriber`: the forms for the parts of a profile.
fn forms(context: &Context<'_>, user: &Object) -> Result<PhpArray, Error> {
    let subject = Value::Object(Object::clone(user));
    let name = read(user, "username")?;
    let mut forms = PhpArray::new();
    for [attribute, button, route, title] in FORMS {
        if (context.is_granted)(attribute, &subject)? {
            let url = context.path(route, php_array!["username" => name.clone()])?;
            forms.insert(button, php_array!["url" => url, "title" => title].into());
        }
    }
    Ok(forms)
}

/// The tabs on the page of a form.
pub(super) fn form_tabs(context: &Context<'_>, payload: &PhpArray) -> Result<Actions, Error> {
    let user = payload.get(&Key::from("user")).and_then(Value::as_object);
    let items = user.map_or_else(|| Ok(PhpArray::new()), |user| forms(context, user))?;
    Ok(Actions { items, dividers: 0 })
}

/// The lists that show only the data of one user.
fn filters(context: &Context<'_>, user: &Object, id: i64) -> Result<PhpArray, Error> {
    let mut filters = PhpArray::new();
    let mut add = |name: &str, title: &str, route: &str| -> Result<(), Error> {
        let url = context.path(route, php_array!["users[]" => id])?;
        filters.insert(name, php_array!["url" => url, "title" => title].into());
        Ok(())
    };
    if read(user, "enabled")?.is_truthy() && context.can("view_other_timesheet")? {
        add("timesheet", "timesheet.filter", "admin_timesheet")?;
    }
    if context.can("view_team")? {
        add("teams", "teams", "admin_team")?;
    }
    Ok(filters)
}

/// `UserSubscriber`: the buttons of a user.
pub(super) fn entity(context: &Context<'_>, user: &Object) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let Some(id) = id_of(user)? else {
        return Ok(actions);
    };
    let subject = Value::Object(Object::clone(user));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    if is_granted("view")? {
        let name = read(user, "username")?;
        let profile = php_array![
            "icon" => "avatar",
            "url" => context.path("user_profile", php_array!["username" => name])?,
            "title" => "profile-stats",
        ];
        actions.add("profile-stats", profile);
        actions.add_divider();
    }

    let mut links = PhpArray::new();
    let of_user = php_array!["user" => id];
    if is_granted("hours")? {
        let url = context.path("user_contract", of_user.clone())?;
        let times = php_array!["url" => url, "title" => "work_times"];
        links.insert("work_times", times.into());
    }
    let is_own = context.user_id == Some(id);
    if is_own && context.can("report:user")? || context.can("report:other")? {
        let routes = ["report_user_week", "report_user_month", "report_user_year"];
        add_reports(context, &mut links, routes, &of_user)?;
    }
    for (name, children) in [
        ("edit", forms(context, user)?),
        ("report", links),
        ("filter", filters(context, user, id)?),
    ] {
        if !children.is_empty() {
            actions.add(name, submenu(children));
        }
    }
    if context.is_index() && is_granted("delete")? {
        actions.add_delete(context.path("admin_user_delete", php_array!["id" => id])?);
    }
    Ok(actions)
}
