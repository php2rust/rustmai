//! `src/Controller/UserController.php`: the list of the users, and the pages
//! that make and delete a user.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::{entity_url, flash_thrown, list, redirect_after_create, signed_in};
use super::form_page::{UPDATE_SUCCESS, is_sent};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, deny_access_unless_granted_on, flash,
    redirect_to_route, render, url,
};
use crate::doctrine::entity::{id, read_text};
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::export::entity::{Extra, USER_COLUMNS};
use crate::form::toolbar::user::{self as toolbar, USER_TOOLBAR_FORM};
use crate::form::user::USER_TYPE;
use crate::form::user_edit::USER_CREATE_TYPE;
use crate::own_field::Location;
use crate::repository;
use crate::repository::query::UserQuery;
use crate::repository::timesheet_statistic;
use crate::services::Services;
use crate::user::preference;
use crate::user::service::delete as delete_user;

const CLASS: &str = "App\\Controller\\UserController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "UserQuery";
const ROUTE: &str = "admin_user";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let page = vec![Parameter::new("page").typed("int")];
    let entity = vec![Parameter::new("id").typed("int")];
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", page, index))
        .with_method(action("exportAction", vec![], export))
        .with_method(action("createAction", vec![], create))
        .with_method(action("deleteAction", entity, delete))
}

/// `new PageSetup('users')` with the page of the help.
fn page_setup() -> PageSetup {
    PageSetup::new("users").with_help("users.html")
}

/// The attributes `IsGranted` of the class.
fn deny_access(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "view_user")
}

/// `getToolbarForm($query)`: the search form.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &UserQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", USER_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns of the list.
fn columns(preferences: &[Object]) -> Result<Columns, Thrown> {
    let mut columns = Columns::default();
    let avatar = php_array![
        "class" => "alwaysVisible w-avatar",
        "title" => Value::Null,
        "orderBy" => false,
    ];
    columns.add_column("avatar", avatar);
    columns.add("username", "alwaysVisible", SortBy::Name);
    for name in ["alias", "account_number", "title"] {
        columns.add(name, "d-none", SortBy::Name);
    }
    for name in ["email", "lastLogin", "roles"] {
        columns.add(name, "d-none", SortBy::Nothing);
    }
    columns.add("system_account", "d-none", SortBy::Field("systemAccount"));
    columns.add_fields(preferences)?;
    columns.add("team", "text-center w-min", SortBy::Nothing);
    columns.add("active", "d-none w-min", SortBy::Nothing);
    columns.add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `indexAction($page)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let user = signed_in(services)?;
    let mut query = UserQuery::new(services.viewer(&user)?);
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let manager = services.database.manager().map_err(throwable)?;
    services.prepare_preferences(&user, Location::List)?;
    let result = repository::user::find(manager, &query).map_err(throwable)?;
    let preferences = preference::columns(Location::List).map_err(throwable)?;
    let table = DataTable {
        name: "user_admin".into(),
        query: query_object(
            "App\\Repository\\Query\\UserQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("admin_user_paginated"),
        reload_events: "kimai.userUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(&preferences).map_err(throwable)?,
    };
    let parameters = php_array![
        "page_setup" => page_setup().with_actions("users").value(),
        "dataTable" => Value::new_object(table),
        "preferences" => list(preferences),
    ];
    render(services, request, "user/index.html.twig", parameters)
}

/// `exportAction()`: a workbook with all users that the search finds.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let user = signed_in(services)?;
    let mut query = UserQuery::new(services.viewer(&user)?);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    toolbar::apply(&form, &mut query).map_err(throwable)?;

    let manager = services.database.manager().map_err(throwable)?;
    services.prepare_preferences(&user, Location::Export)?;
    let users = repository::user::find_all(manager, &query).map_err(throwable)?;
    entity_file(
        services,
        request,
        &USER_COLUMNS,
        Extra::Preferences,
        &users,
        "users",
    )
}

/// `createAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, "create_user")?;
    let user = signed_in(services)?;
    let service = services.user_service(request, &user)?;
    let new = service.create().map_err(throwable)?;
    let options = php_array![
        "action" => url(services, "admin_user_create", PhpArray::new())?,
        "method" => "POST",
        "include_supervisor" => services.is_granted("supervisor_other_profile")?,
        "include_teams" => services.is_granted("teams_other_profile")?,
        "include_roles" => services.is_granted("roles_other_profile")?,
    ];
    let form = services
        .form_factory(request, &user)?
        .create(USER_CREATE_TYPE, Value::Object(new.clone()), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        let saved = service.save(&new);
        saved.map_err(|error| throwable(error.into_thrown()))?;
        flash(request, "success", UPDATE_SUCCESS)?;
        // The user is there, also if these preferences are not.
        let _ = service.store_default_preferences(&new);
        let name = read_text(&new, "username").map_err(throwable)?;
        let address = url(
            services,
            "user_profile_edit",
            php_array!["username" => name],
        )?;
        return redirect_after_create(&address);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "user" => Value::Object(new),
        "form" => view_object(&view),
    ];
    render(services, request, "user/create.html.twig", parameters)
}

/// The form that asks before a user is deleted.
fn delete_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    deleted: &Object,
) -> Result<FormRef, Throwable> {
    let attributes = php_array![
        "data-form-event" => "kimai.userUpdate kimai.userDelete",
        "data-msg-success" => "action.delete.success",
        "data-msg-error" => "action.delete.error",
    ];
    let builder = services
        .form_factory(request, &signed_in(services)?)?
        .create_builder(
            form_type::CLASS,
            Value::Null,
            php_array!["attr" => attributes],
        )
        .map_err(throwable)?;
    let ignored = PhpArray::list([Value::Object(deleted.clone())]);
    let options = php_array!["ignore_users" => ignored, "required" => false];
    builder
        .add("user".into(), Some(USER_TYPE), options)
        .map_err(throwable)?;
    let action = entity_url(services, "admin_user_delete", deleted)?;
    let action = action.to_php_string().unwrap_or_default();
    builder
        .set_action(&action.to_string_lossy())
        .map_err(throwable)?;
    builder.set_method("POST").map_err(throwable)?;
    builder.get_form().map_err(throwable)
}

/// `deleteAction($userToDelete)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let deleted = find(services, USER, arguments.get(1).map_or(0, to_int))?;
    deny_access(services)?;
    deny_access_unless_granted_on(services, "delete", &Value::Object(deleted.clone()))?;
    let form = delete_form(services, request, &deleted)?;
    if is_sent(request, &form)? {
        let replacement = form.get("user").and_then(|field| field.get_data());
        let replacement = replacement.map_err(throwable)?;
        match delete_user(&services.database, &deleted, replacement.as_object()) {
            Ok(()) => flash(request, "success", "action.delete.success")?,
            Err(error) => flash_thrown(request, &error, "action.delete.error")?,
        }
        return redirect_to_route(services, request, ROUTE);
    }
    let statistic = || {
        let (manager, user) = (services.database.manager()?, id(&deleted)?);
        Ok::<_, Thrown>(php_array![
            "recordsTotal" => timesheet_statistic::records(manager, user)?,
            "durationTotal" => timesheet_statistic::duration(manager, &None, Some(user))?,
        ])
    };
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "user" => Value::Object(deleted.clone()),
        "stats" => statistic().map_err(throwable)?,
        "form" => view_object(&view),
    ];
    render(services, request, "user/delete.html.twig", parameters)
}
