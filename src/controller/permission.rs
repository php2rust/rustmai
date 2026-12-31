//! `src/Controller/PermissionController.php`: the page with the permissions of
//! the roles, and `deleteRole()` of `src/API/UserController.php`.

use std::collections::BTreeMap;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, Thrown, Value, php_array,
};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::CsrfToken;

use super::entity_pages::{flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent};
use super::page_setup::PageSetup;
use super::timesheet_form::find;
use super::{Body, action, deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::api::no_content;
use crate::doctrine::entity::{read_text, write};
use crate::doctrine::mapping::ROLE;
use crate::error::throwable;
use crate::form::role::ROLE_TYPE;
use crate::plugin::plugins;
use crate::repository::{role as roles, user};
use crate::role::{self, SYSTEM_ROLES};
use crate::security::permissions::{self, RolePermissions, SUPER_ADMIN_PERMISSIONS};
use crate::services::Services;
use crate::user::{ROLE_ADMIN, ROLE_SUPER_ADMIN, ROLE_TEAMLEAD, ROLE_USER};

const CLASS: &str = "App\\Controller\\PermissionController";
const ROUTE: &str = "admin_user_permissions";
/// `PermissionController::TOKEN_NAME`.
const TOKEN_NAME: &str = "user_role_permissions";

/// The titles of the sections, with a part of the names of their permissions.
/// A permission is in the last section that fits.
const SECTIONS: [(&str, &str); 20] = [
    ("Export", "_export"),
    ("Invoice", "_invoice"),
    ("Teams", "_team"),
    ("Tags", "_tag"),
    ("User profile (other)", "_other_profile"),
    ("User profile (own)", "_own_profile"),
    ("User", "_user"),
    ("Customer", "_customer"),
    ("Customer (team member)", "_team_customer"),
    ("Customer (team leader)", "_teamlead_customer"),
    ("Project", "_project"),
    ("Project (team member)", "_team_project"),
    ("Project (team leader)", "_teamlead_project"),
    ("Activity", "_activity"),
    ("Activity (team member)", "_team_activity"),
    ("Activity (team leader)", "_teamlead_activity"),
    ("Timesheet", "_timesheet"),
    ("Timesheet (other)", "_other_timesheet"),
    ("Timesheet (own)", "_own_timesheet"),
    ("Reporting", "_reporting"),
];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let names = vec![
        Parameter::new("role"),
        Parameter::new("name").typed("string"),
    ];
    Class::new(CLASS)
        .with_method(action("permissions", vec![], list))
        .with_method(action("createRole", vec![], create))
        .with_method(action("savePermission", names, save_permission))
}

/// `new PageSetup('profile.roles')` with the page of the help.
fn page_setup() -> PageSetup {
    PageSetup::new("profile.roles").with_help("permissions.html")
}

/// The attributes `IsGranted` of the class.
fn deny_access(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "role_permissions")
}

/// The object `manager` of the template.
#[derive(Debug)]
struct Permissions(RolePermissions);

impl PhpObject for Permissions {
    fn class(&self) -> &'static str {
        "App\\Security\\RolePermissionManager"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        vec!["hasPermission".to_owned()]
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if !name.eq_ignore_ascii_case("hasPermission") {
            return None;
        }
        let text = |index: usize| {
            let text = arguments.get(index).and_then(Value::to_php_string);
            text.map_or_default(|text| text.to_string_lossy().into_owned())
        };
        Some(Ok(Value::Bool(self.0.has(&text(0), &text(1)))))
    }
}

/// The permissions by the titles of their sections. The last section has those
/// that are in no other one.
fn sorted_permissions() -> PhpArray {
    let mut rows = permission_rows();
    for plugin in plugins() {
        plugin.change_permissions(&mut rows);
    }
    let rows = rows.iter().map(|(title, names)| {
        let names = names.iter().map(|name| Value::from(*name));
        (title.as_str(), Value::from(PhpArray::list(names)))
    });
    PhpArray::from_iter(rows)
}

/// The rows of the page before the plugins change them.
fn permission_rows() -> Vec<(String, Vec<&'static str>)> {
    let mut sections: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut other = Vec::new();
    let plugins = plugins().iter();
    let plugins = plugins.flat_map(|plugin| plugin.permission_sections());
    let titles: Vec<_> = SECTIONS.iter().chain(plugins).collect();
    for (title, _) in &titles {
        sections.entry(title).or_default();
    }
    for permission in permissions::all() {
        let mut fitting = titles.iter().rev();
        match fitting.find(|(_, part)| permission.contains(part)) {
            Some((title, _)) => sections.entry(title).or_default().push(permission),
            None => other.push(permission),
        }
    }
    let sections = sections.into_iter().chain([("Other", other)]);
    sections
        .map(|(title, names)| (title.to_owned(), names))
        .collect()
}

/// All roles, from the most powerful to the least powerful one, with the
/// custom roles before the last one. It stores the roles of the application
/// that are not in the database.
fn sorted_roles(services: &Services) -> Result<PhpArray, Thrown> {
    let mut stored = Vec::new();
    for role in roles::all(services.database.manager()?)? {
        stored.push((read_text(&role, "name")?, role));
    }
    for name in SYSTEM_ROLES {
        if stored.iter().all(|(known, _)| *known != name) {
            let role = role::new(name)?;
            services.database.store(&role)?;
            stored.push((name.to_owned(), role));
        }
    }
    let rank = |name: &str| match name {
        ROLE_SUPER_ADMIN => 0,
        ROLE_ADMIN => 1,
        ROLE_TEAMLEAD => 2,
        ROLE_USER => 4,
        _ => 3,
    };
    stored.sort_by_key(|(name, _)| rank(name));
    let stored = stored.into_iter().map(|(_, role)| Value::Object(role));
    Ok(PhpArray::list(stored))
}

/// `permissions()`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let roles = sorted_roles(services).map_err(throwable)?;
    let manager = services.database.manager().map_err(throwable)?;
    let users = user::find_enabled(manager).map_err(throwable)?;
    let token = services.csrf_tokens.refresh_token(TOKEN_NAME);
    let permissions = services.permissions.permissions().map_err(throwable)?;
    let names = |names: &[&str]| PhpArray::list(names.iter().copied().map(Value::from));
    let parameters = php_array![
        "users" => PhpArray::list(users.into_iter().map(Value::Object)),
        "page_setup" => page_setup().with_actions("user_permissions").value(),
        "token" => token.map_err(throwable)?.get_value(),
        "roles" => roles,
        "sorted" => sorted_permissions(),
        "manager" => Value::new_object(Permissions(permissions.clone())),
        "system_roles" => names(&SYSTEM_ROLES),
        "always_apply_superadmin" => names(&SUPER_ADMIN_PERMISSIONS),
    ];
    render(
        services,
        request,
        "permission/permissions.html.twig",
        parameters,
    )
}

/// `createRole()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let role = construct(ROLE, &[]).map_err(throwable)?;
    let action = url(services, "admin_user_roles", PhpArray::new())?;
    let options = php_array!["action" => action, "method" => "POST"];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(ROLE_TYPE, Value::Object(role.clone()), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(&role) {
            Ok(()) => flash(request, "success", UPDATE_SUCCESS)?,
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
        return redirect_to_route(services, request, ROUTE);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "form" => view_object(&view),
        "role" => Value::Object(role),
    ];
    render(
        services,
        request,
        "permission/edit_role.html.twig",
        parameters,
    )
}

/// `new BadRequestHttpException($message)`.
fn bad_request(message: &str) -> Throwable {
    HttpException::bad_request(HttpArgs::message(message)).throwable()
}

/// `savePermission($role, $name)`.
fn save_permission(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let role = find(services, ROLE, arguments.get(1).map_or(0, to_int))?;
    deny_access(services)?;
    // The token is not in the address, because servers and browsers store it.
    let payload = request.with_mut(Request::to_array).unwrap_or_default();
    let token = match payload.get(&Key::from("token")) {
        Some(Value::String(token)) => Some(token.to_string_lossy().into_owned()),
        _ => None,
    };
    let is_valid = token.is_some_and(|token| {
        let token = CsrfToken::new(TOKEN_NAME, Some(&token));
        services.csrf_tokens.is_token_valid(&token).unwrap_or(false)
    });
    if !is_valid {
        return Err(bad_request("Invalid CSRF token"));
    }
    let Some(&Value::Bool(is_allowed)) = payload.get(&Key::from("value")) else {
        return Err(bad_request("Missing or invalid parameter \"value\""));
    };

    let name = arguments.get(2).and_then(Value::to_php_string);
    let name = name.map_or_default(|name| name.to_string_lossy().into_owned());
    if !permissions::is_registered(&name) {
        let arguments = HttpArgs::message(format!("Unknown permission: {name}"));
        return Err(throwable(HttpException::not_found(arguments)));
    }
    let role_name = read_text(&role, "name").map_err(throwable)?;
    let is_fixed =
        role_name == ROLE_SUPER_ADMIN && SUPER_ADMIN_PERMISSIONS.contains(&name.as_str());
    if !is_allowed && is_fixed {
        let message =
            format!("Permission \"{name}\" cannot be deactivated for role \"{role_name}\"");
        return Err(bad_request(&message));
    }

    let result = store_permission(services, &role, &name, is_allowed);
    if let Err(error) = result {
        flash_thrown(request, &error, UPDATE_ERROR)?;
        return Err(bad_request(""));
    }
    // A new token would refuse the clicks of a fast user.
    let token = services
        .csrf_tokens
        .get_token(TOKEN_NAME)
        .map_err(throwable)?;
    let data = php_array!["token" => token.get_value()];
    JsonResponse::new(data.into(), 200, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `saveRolePermission($permission)`.
fn store_permission(
    services: &Services,
    role: &Object,
    name: &str,
    is_allowed: bool,
) -> Result<(), Thrown> {
    let permission = roles::permission(services.database.manager()?, role, name)?;
    write(&permission, "allowed", Value::Bool(is_allowed))?;
    services.database.store(&permission)
}

/// `deleteRole($role)` of the API.
pub(super) fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let role = find(services, ROLE, arguments.get(1).map_or(0, to_int))?;
    deny_access(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    roles::delete(manager, &role).map_err(throwable)?;
    no_content()
}
