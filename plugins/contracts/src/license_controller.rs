//! `Controller/LicenseController.php`.

use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable};
use kimai_rs::controller::form_page::{UPDATE_SUCCESS, is_sent, show_save_error};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{handle_search, query_object};
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, find, flash, redirect_to_route, render, signed_in,
    url,
};
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::error::throwable;
use kimai_rs::repository::query::BaseQuery;
use kimai_rs::services::Services;
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::entity::LICENSE;
use crate::form::{self, LICENSE_FORM, LICENSE_SEARCH_FORM};
use crate::query::license_query;
use crate::{EDIT_LICENSES, VIEW_LICENSES, repository};

const CLASS: &str = "KimaiPlugin\\ContractsBundle\\Controller\\LicenseController";
pub(crate) const ROUTE: &str = "contracts_licenses";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let parameter = |name| vec![Parameter::new(name).typed("int")];
    Class::new(CLASS)
        .with_method(method("indexAction", parameter("page"), index))
        .with_method(method("createAction", vec![], create))
        .with_method(method("editAction", parameter("id"), edit))
}

/// `getToolbarForm($query)`.
fn search_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    query: &BaseQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.page])?,
    ];
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let data = form::license_search_data(query);
    factory
        .create_named("", LICENSE_SEARCH_FORM, data, options)
        .map_err(throwable)
}

fn columns() -> Columns {
    let mut columns = Columns::default();
    columns.add_column("name", php_array!["class" => "alwaysVisible"]);
    columns.add_column("vendor", php_array!["title" => "contracts.vendor"]);
    for (name, class, title) in [
        (
            "purchase_price",
            "text-end w-min",
            "contracts.purchase_price",
        ),
        ("term_months", "text-center w-min", "contracts.term_months"),
        ("renewal_date", "w-min", "contracts.renewal_date"),
    ] {
        columns.add_with_title(name, class, title);
    }
    let cancelled = php_array![
        "class" => "w-min",
        "title" => "contracts.cancelled_date",
        "orderBy" => false,
    ];
    columns.add_column("cancelled_date", cancelled);
    columns.add_column("actions", php_array!["class" => "actions"]);
    columns
}

/// `indexAction($page)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW_LICENSES)?;
    let user = signed_in(services)?;
    let mut query = license_query();
    query.page = arguments.get(1).map_or(1, to_int).max(1);
    let form = search_form(services, request, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, "LicenseQuery")? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        form::apply_license(&form, &mut query).map_err(throwable)?;
    }
    let result = repository::license_page(&services.database, &query).map_err(throwable)?;
    let table = DataTable {
        name: "contracts_licenses".into(),
        query: query_object(
            "KimaiPlugin\\ContractsBundle\\Repository\\Query\\LicenseQuery",
            &query,
            query.count_filter(&license_query()),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("contracts_licenses_paginated"),
        reload_events: "kimai.contractLicenseUpdate kimai.contractLicenseDelete",
        search_form: Some(form),
        batch_form: None,
        columns: columns(),
    };
    let page = PageSetup::new("contracts.licenses").with_actions("contracts_licenses");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
    ];
    let page = "@Contracts/license/index.html.twig";
    render(services, request, page, parameters)
}

/// `createAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW_LICENSES)?;
    deny_access_unless_granted(services, EDIT_LICENSES)?;
    let license = construct(LICENSE, &[]).map_err(throwable)?;
    save(services, request, &license)
}

/// `editAction($license)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let license = find(services, LICENSE, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, VIEW_LICENSES)?;
    deny_access_unless_granted(services, EDIT_LICENSES)?;
    save(services, request, &license)
}

/// `renderLicenseForm($license, $request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    license: &Object,
) -> Result<Response, Throwable> {
    let action = match id_of(license).map_err(throwable)? {
        Some(id) => url(services, "contracts_licenses_edit", php_array!["id" => id])?,
        None => url(services, "contracts_licenses_create", PhpArray::new())?,
    };
    let options = php_array!["action" => action, "method" => "POST"];
    let value = Value::Object(license.clone());
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(LICENSE_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(license) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => show_save_error(request, &SaveError::Other(error), &form)?,
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("contracts.licenses").value(),
        "license" => value,
        "form" => view_object(&view),
    ];
    let page = "@Contracts/license/edit.html.twig";
    render(services, request, page, parameters)
}
