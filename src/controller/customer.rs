//! `src/Controller/CustomerController.php`: the list of the customers. The
//! pages for one customer are in `customer_form.rs` and
//! `customer_details.rs`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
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
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::{
    action, customer_details, customer_form, deny_access_unless_granted_on, locale,
    redirect_to_route, render, url,
};
use crate::date_time_factory::DateTimeFactory;
use crate::error::{message, throwable};
use crate::form::toolbar::customer::{self as toolbar, CUSTOMER_TOOLBAR_FORM};
use crate::repository::customer;
use crate::repository::query::CustomerQuery;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\CustomerController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "CustomerQuery";
pub(super) const ROUTE: &str = "admin_customer";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let page = Parameter::new("page").typed("int");
    let id_of = |name| Parameter::new(name).typed("int");
    let id = || vec![id_of("id")];
    let optional = |name| id_of(name).nullable().with_default(Value::Null);
    let action = |name, parameters, body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", vec![page], index))
        .with_method(action("createAction", vec![], customer_form::create))
        .with_method(action("editAction", id(), customer_form::edit))
        .with_method(action(
            "teamPermissionsAction",
            id(),
            customer_form::permissions,
        ))
        .with_method(action("deleteAction", id(), customer_form::delete))
        .with_method(action("detailsAction", id(), customer_details::details))
        .with_method(action(
            "projectsAction",
            vec![
                optional("id"),
                optional("customer"),
                Parameter::new("page").typed("int"),
            ],
            customer_details::projects,
        ))
        .with_method(action(
            "addCommentAction",
            id(),
            customer_details::add_comment,
        ))
        .with_method(action("addRateAction", id(), customer_details::add_rate))
        .with_method(action(
            "editRateAction",
            vec![id_of("id"), id_of("rate")],
            customer_details::edit_rate,
        ))
}

/// `createPageSetup()`.
pub(super) fn page_setup() -> PageSetup {
    PageSetup::new("customers").with_help("customer.html")
}

/// `getToolbarForm($query, $request)`: the search form.
fn toolbar_form(
    services: &Services,
    request: &RequestHandle,
    factory: &dyn FormFactoryInterface,
    query: &CustomerQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
        "locale" => locale(request),
    ];
    let data = Value::Array(toolbar::data(query));
    factory
        .create_named("", CUSTOMER_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(services: &Services) -> Result<Columns, Throwable> {
    let customer = Value::from("customer");
    let mut columns = Columns::default();
    columns.add("name", "alwaysVisible", SortBy::Name);
    columns.add_with_title("comment", "d-none", "description");
    for (name, class) in [
        ("number", "d-none w-min"),
        ("company", "d-none"),
        ("vat_id", "d-none w-min"),
        ("contact", "d-none"),
    ] {
        columns.add(name, class, SortBy::Name);
    }
    columns.add_with_title("street", "d-none", "address");
    for (name, class) in [
        ("city", "d-none"),
        ("country", "d-none w-min"),
        ("language", "d-none w-min"),
        ("currency", "d-none w-min"),
        ("phone", "d-none"),
        ("fax", "d-none"),
        ("mobile", "d-none"),
        ("email", "d-none"),
        ("homepage", "d-none"),
        ("invoice_email", "d-none"),
    ] {
        columns.add(name, class, SortBy::Name);
    }
    for (name, permission) in [("budget", "budget_money"), ("timeBudget", "budget_time")] {
        if services.is_granted_on(permission, &customer)? {
            columns.add_with_title(name, "d-none text-end w-min", name);
        }
    }
    columns.add("billable", "d-none text-center w-min", SortBy::Nothing);
    columns.add("team", "text-center w-min", SortBy::Nothing);
    columns.add("visible", "d-none text-center w-min", SortBy::Name);
    columns.add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `indexAction($page)`: the list.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"customer".into())?;
    let user = services.current_user()?;
    let user = user.ok_or_else(|| message("the list needs a user"))?;

    let mut query = CustomerQuery::new(services.viewer(&user)?);
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, request, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let manager = services.database.manager().map_err(throwable)?;
    let result = customer::find(manager, &query).map_err(throwable)?;
    let table = DataTable {
        name: "customer_admin",
        query: query_object(
            "App\\Repository\\Query\\CustomerQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.customers,
        pagination: result.pagination,
        pagination_route: "admin_customer_paginated",
        reload_events: "kimai.customerUpdate kimai.customerDelete kimai.customerTeamUpdate",
        search_form: form,
        batch_form: None,
        columns: columns(services)?,
    };
    let page = page_setup().with_actions("customers");
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let now = dates.date("").map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "metaColumns" => PhpArray::new(),
        "now" => DateTime::object(now),
    ];
    render(services, request, "customer/index.html.twig", parameters)
}
