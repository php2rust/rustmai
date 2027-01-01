//! `src/Controller/CustomerController.php`: the list of the customers. The
//! pages for one customer are in `customer_form.rs` and
//! `customer_details.rs`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::{Deletion, Detail, EntityPages, Routes, list};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::{
    Body, action, customer_details, customer_form, deny_access_unless_granted_on, locale,
    redirect_to_route, render, url,
};
use crate::budget::Owner;
use crate::customer::{link, service};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE};
use crate::error::{message, throwable};
use crate::export::entity::{CUSTOMER_COLUMNS, Extra};
use crate::form::customer::{
    CUSTOMER_COMMENT_FORM, CUSTOMER_RATE_FORM, CUSTOMER_TEAM_PERMISSION_FORM,
};
use crate::form::select::CUSTOMER_TYPE;
use crate::form::toolbar::customer::{self as toolbar, CUSTOMER_TOOLBAR_FORM};
use crate::own_field::{self, Location};
use crate::repository::query::CustomerQuery;
use crate::repository::{choices, customer};
use crate::services::Services;

const CLASS: &str = "App\\Controller\\CustomerController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "CustomerQuery";
const ROUTE: &str = "admin_customer";

/// The comments on a customer.
pub(super) const COMMENTS: Detail = Detail {
    class: CUSTOMER_COMMENT,
    form: CUSTOMER_COMMENT_FORM,
    add: "customer_comment_add",
};

/// The pages for one customer.
pub(super) const PAGES: EntityPages = EntityPages {
    class: CUSTOMER,
    name: "customer",
    owner: Owner::Customer,
    page_setup,
    routes: Routes {
        list: ROUTE,
        details: "customer_details",
        permissions: "admin_customer_permissions",
        create_team: "customer_team_create",
        delete: "admin_customer_delete",
        edit_rate: "admin_customer_rate_edit",
    },
    rate: Detail {
        class: CUSTOMER_RATE,
        form: CUSTOMER_RATE_FORM,
        add: "admin_customer_rate_add",
    },
    permission_form: CUSTOMER_TEAM_PERMISSION_FORM,
    link,
    deletion: Deletion {
        event: "kimai.customerDelete",
        field: CUSTOMER_TYPE,
        replacements: |manager, viewer, deleted, _| {
            choices::customers(manager, viewer, &[], Some(id(deleted)?))
        },
        delete: service::delete,
    },
};

pub(super) fn class(services: &Arc<Services>) -> Class {
    let page = Parameter::new("page").typed("int");
    let id_of = |name| Parameter::new(name).typed("int");
    let id = || vec![id_of("id")];
    let optional = |name| id_of(name).nullable().with_default(Value::Null);
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", vec![page], index))
        .with_method(action("createAction", vec![], customer_form::create))
        .with_method(action("editAction", id(), customer_form::edit))
        .with_method(action("teamPermissionsAction", id(), |s, r, a| {
            PAGES.permissions(s, r, a)
        }))
        .with_method(action("deleteAction", id(), |s, r, a| {
            PAGES.delete(s, r, a)
        }))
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
        .with_method(action("addCommentAction", id(), |s, r, a| {
            PAGES.add_comment(&COMMENTS, s, r, a)
        }))
        .with_method(action("addRateAction", id(), |s, r, a| {
            PAGES.add_rate(s, r, a)
        }))
        .with_method(action(
            "editRateAction",
            vec![id_of("id"), id_of("rate")],
            |s, r, a| PAGES.edit_rate(s, r, a),
        ))
        .with_method(action("createTeam", id(), |s, r, a| {
            PAGES.create_team(s, r, a)
        }))
        .with_method(action("exportAction", vec![], export))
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
    let data = toolbar::data(query);
    factory
        .create_named("", CUSTOMER_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(services: &Services, fields: &[Object]) -> Result<Columns, Throwable> {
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
    columns.add_fields(fields).map_err(throwable)?;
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
    let fields =
        own_field::columns(own_field::Owner::Customer, Location::List).map_err(throwable)?;
    let table = DataTable {
        name: "customer_admin".into(),
        query: query_object(
            "App\\Repository\\Query\\CustomerQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("admin_customer_paginated"),
        reload_events: "kimai.customerUpdate kimai.customerDelete kimai.customerTeamUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(services, &fields)?,
    };
    let page = page_setup().with_actions("customers");
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let now = dates.date("").map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "metaColumns" => list(fields),
        "now" => DateTime::object(now),
    ];
    render(services, request, "customer/index.html.twig", parameters)
}

/// `exportAction()`: a workbook with all customers that the search finds.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"customer".into())?;
    let user = services.current_user()?;
    let user = user.ok_or_else(|| message("the export needs a user"))?;

    let mut query = CustomerQuery::new(services.viewer(&user)?);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, request, &*factory, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    toolbar::apply(&form, &mut query).map_err(throwable)?;

    let manager = services.database.manager().map_err(throwable)?;
    let customers = customer::find_all(manager, &query).map_err(throwable)?;
    entity_file(
        services,
        request,
        &CUSTOMER_COLUMNS,
        Extra::Fields(own_field::Owner::Customer, Location::Export),
        &customers,
        "customers",
    )
}
