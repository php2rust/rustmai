//! `src/Controller/UserController.php`: the list of the users.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::signed_in;
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::{Body, action, deny_access_unless_granted, redirect_to_route, render, url};
use crate::error::throwable;
use crate::export::entity::USER_COLUMNS;
use crate::form::toolbar::user::{self as toolbar, USER_TOOLBAR_FORM};
use crate::repository;
use crate::repository::query::UserQuery;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\UserController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "UserQuery";
const ROUTE: &str = "admin_user";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let page = vec![Parameter::new("page").typed("int")];
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", page, index))
        .with_method(action("exportAction", vec![], export))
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
fn columns() -> Columns {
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
    columns.add("team", "text-center w-min", SortBy::Nothing);
    columns.add("active", "d-none w-min", SortBy::Nothing);
    columns.add("actions", "actions", SortBy::Name);
    columns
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
    let result = repository::user::find(manager, &query).map_err(throwable)?;
    let table = DataTable {
        name: "user_admin",
        query: query_object(
            "App\\Repository\\Query\\UserQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: "admin_user_paginated",
        reload_events: "kimai.userUpdate",
        search_form: form,
        batch_form: None,
        columns: columns(),
    };
    let parameters = php_array![
        "page_setup" => page_setup().with_actions("users").value(),
        "dataTable" => Value::new_object(table),
        // Only a plugin shows preferences here.
        "preferences" => PhpArray::new(),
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
    let users = repository::user::find_all(manager, &query).map_err(throwable)?;
    entity_file(services, request, &USER_COLUMNS, &users, "users")
}
