//! `Controller/ContractController.php` and `Service/DuplicateWarning.php`.

use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable};
use kimai_rs::controller::entity_export::entity_file;
use kimai_rs::controller::form_page::{UPDATE_SUCCESS, is_sent, show_save_error};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{handle_search, query_object};
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, find, flash, locale, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::doctrine::entity::{id, id_of, related, text};
use kimai_rs::error::throwable;
use kimai_rs::export::entity::{Column, Extra, Kind};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entity::{CONTRACT, amount, customer_label, due_date, new_contract};
use crate::form::{self, CONTRACT_FORM, CONTRACT_SEARCH_FORM, INCLUDE_LICENSE};
use crate::query::ContractQuery;
use crate::{EDIT, VIEW, VIEW_LICENSES, repository};

const CLASS: &str = "KimaiPlugin\\ContractsBundle\\Controller\\ContractController";
pub(crate) const ROUTE: &str = "contracts";
/// The field that permits a second contract with the same data.
const ALLOW_DUPLICATE: &str = "allowDuplicate";

/// The columns of the file, from the attributes of the class.
const FILE_COLUMNS: [Column; 14] = [
    Column::new("id", "id", Kind::Number),
    Column {
        read: |contract, _| customer_label(contract),
        ..Column::text("customer", "customer")
    },
    Column::text("name", "contracts.contract"),
    Column::text("comment", "contracts.comment"),
    Column::new("start", "contracts.start", Kind::Date),
    Column::new("end", "contracts.end", Kind::Date),
    Column::new("visible", "contracts.visible", Kind::Boolean),
    Column {
        read: amount,
        ..Column::new("price", "contracts.price", Kind::Number)
    },
    Column::new("termMonths", "contracts.term_months", Kind::Number),
    Column::new("lastInvoiceDate", "contracts.last_invoice_date", Kind::Date),
    Column {
        read: |contract, _| Ok(due_date(contract)?.map_or(Value::Null, DateTime::object)),
        ..Column::new("dueDate", "contracts.due_date", Kind::Date)
    },
    Column::new(
        "invoiceByEmail",
        "contracts.invoice_by_email",
        Kind::Boolean,
    ),
    Column {
        read: |contract, _| match related(contract, "license")? {
            Some(license) => kimai_rs::doctrine::entity::read(&license, "name"),
            None => Ok(Value::Null),
        },
        ..Column::text("license", "contracts.license")
    },
    Column::text("externalId", "contracts.external_id"),
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let parameter = |name| vec![Parameter::new(name).typed("int")];
    Class::new(CLASS)
        .with_method(method("indexAction", parameter("page"), index))
        .with_method(method("exportAction", vec![], export))
        .with_method(method("createAction", vec![], create))
        .with_method(method("editAction", parameter("id"), edit))
}

/// `getToolbarForm($query)`.
fn search_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    query: &ContractQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
        INCLUDE_LICENSE => services.is_granted(VIEW_LICENSES)?,
    ];
    let factory = services.form_factory(request, &signed_in(services)?)?;
    factory
        .create_named("", CONTRACT_SEARCH_FORM, form::search_data(query), options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(services: &Services) -> Result<Columns, Throwable> {
    let mut columns = Columns::default();
    let mut add = |name: &str, class: &str, title: Option<&str>, is_sorted: bool| {
        let mut column = php_array!["class" => class];
        if let Some(title) = title {
            column.insert("title", title.into());
        }
        if !is_sorted {
            column.insert("orderBy", false.into());
        }
        columns.add_column(name, column);
    };
    add("customer", "alwaysVisible", None, true);
    for (name, class, title, is_sorted) in [
        ("name", "alwaysVisible", "contracts.contract", true),
        ("comment", "", "contracts.comment", true),
        ("start", "d-none w-min", "contracts.start", true),
        ("end", "d-none w-min", "contracts.end", true),
        ("price", "text-end w-min", "contracts.price", true),
        (
            "term_months",
            "text-center w-min",
            "contracts.term_months",
            true,
        ),
        (
            "last_invoice_date",
            "w-min",
            "contracts.last_invoice_date",
            true,
        ),
        ("due_date", "w-min", "contracts.due_date", true),
        (
            "invoice_by_email",
            "d-none text-center w-min",
            "contracts.invoice_by_email",
            false,
        ),
    ] {
        add(name, class, Some(title), is_sorted);
    }
    if services.is_granted(VIEW_LICENSES)? {
        add("license", "d-none", Some("contracts.license"), false);
    }
    add("created_at", "d-none w-min", Some("created_at"), true);
    let class = "d-none text-center w-min";
    add("visible", class, Some("contracts.visible"), false);
    add("actions", "actions", None, true);
    Ok(columns)
}

/// `indexAction($page)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let mut query = ContractQuery::default();
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let form = search_form(services, request, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, "ContractQuery")? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        form::apply(&form, &mut query).map_err(throwable)?;
    }
    let database = &services.database;
    let result = repository::contract_page(database, &query).map_err(throwable)?;
    let table = DataTable {
        name: "contracts".into(),
        query: query_object(
            "KimaiPlugin\\ContractsBundle\\Repository\\Query\\ContractQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("contracts_paginated"),
        reload_events: "kimai.contractUpdate kimai.contractDelete",
        search_form: Some(form),
        batch_form: None,
        columns: columns(services)?,
    };
    let total = repository::price_sum(database, &query).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("contracts.title").with_actions("contracts").value(),
        "dataTable" => Value::new_object(table),
        "price_total" => total,
    ];
    let page = "@Contracts/contract/index.html.twig";
    render(services, request, page, parameters)
}

/// `exportAction()`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let mut query = ContractQuery::default();
    let form = search_form(services, request, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    form::apply(&form, &mut query).map_err(throwable)?;
    let contracts = repository::contracts(&services.database, &query).map_err(throwable)?;
    let columns = &FILE_COLUMNS;
    entity_file(
        services,
        request,
        columns,
        Extra::Nothing,
        &contracts,
        "contracts",
    )
}

/// `createAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    deny_access_unless_granted(services, EDIT)?;
    let contract = new_contract().map_err(throwable)?;
    save(services, request, &contract)
}

/// `editAction($contract)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let contract = find(services, CONTRACT, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, VIEW)?;
    deny_access_unless_granted(services, EDIT)?;
    save(services, request, &contract)
}

/// `DuplicateWarning::check()`: a text with the contracts that have the same
/// data.
fn duplicate_warning(
    services: &Services,
    request: &RequestHandle,
    contract: &Object,
) -> Result<Option<String>, Throwable> {
    let found = repository::duplicates(&services.database, contract).map_err(throwable)?;
    if found.is_empty() {
        return Ok(None);
    }
    let names = found.iter().map(|other| {
        let label = text(&customer_label(other)?).unwrap_or_else(|| "-".to_owned());
        Ok::<_, Thrown>(format!("#{} {label}", id(other)?))
    });
    let names: Vec<String> = names.collect::<Result<_, _>>().map_err(throwable)?;
    let values = php_array!["%list%" => names.join(", ")];
    let translator = RequestTranslator::new(locale(request));
    let warning = translator.trans(Some(b"contracts.duplicate_warning"), &values, None, None);
    let warning = warning.map_err(throwable)?;
    Ok(Some(warning.to_string_lossy().into_owned()))
}

/// Shows the warning about a duplicate, if the user did not permit it. The
/// form must be valid.
pub(crate) fn has_duplicate(
    services: &Services,
    request: &RequestHandle,
    form: &FormRef,
    contract: &Object,
) -> Result<bool, Throwable> {
    let Some(warning) = duplicate_warning(services, request, contract)? else {
        return Ok(false);
    };
    let field = form.get(ALLOW_DUPLICATE).map_err(throwable)?;
    if matches!(field.get_data().map_err(throwable)?, Value::Bool(true)) {
        return Ok(false);
    }
    let error = FormError::message(warning);
    field.add_error(error).map_err(throwable)?;
    Ok(true)
}

/// `renderContractForm($contract, $request, $duplicateWarning)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    contract: &Object,
) -> Result<Response, Throwable> {
    let action = match id_of(contract).map_err(throwable)? {
        Some(id) => url(services, "contracts_edit", php_array!["id" => id])?,
        None => url(services, "contracts_create", PhpArray::new())?,
    };
    let options = php_array![
        "action" => action,
        "method" => "POST",
        INCLUDE_LICENSE => services.is_granted(VIEW_LICENSES)?,
    ];
    let value = Value::Object(contract.clone());
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(CONTRACT_FORM, value.clone(), options)
        .map_err(throwable)?;
    let mut shows_duplicate = false;
    if is_sent(request, &form)? {
        shows_duplicate = has_duplicate(services, request, &form, contract)?;
        if !shows_duplicate {
            match repository::save_contract(&services.database, contract) {
                Ok(()) => {
                    flash(request, "success", UPDATE_SUCCESS)?;
                    return redirect_to_route(services, request, ROUTE);
                }
                Err(error) => show_save_error(request, &SaveError::Other(error), &form)?,
            }
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("contracts.title").value(),
        "contract" => value,
        "form" => view_object(&view),
        "show_duplicate" => shows_duplicate,
    ];
    let page = "@Contracts/contract/edit.html.twig";
    render(services, request, page, parameters)
}
