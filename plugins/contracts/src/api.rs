//! `API/ContractController.php` and `API/LicenseController.php`.

use std::sync::Arc;

use kimai_rs::api::parameters::{Parameters, Rule};
use kimai_rs::api::{no_content, response};
use kimai_rs::controller::api_form::{Missing, refusal, submitted};
use kimai_rs::controller::api_list::{Listed, base_query, visibility};
use kimai_rs::controller::{Body, action, deny_access_unless_granted, find};
use kimai_rs::doctrine::entity::{id_of, read, related};
use kimai_rs::doctrine::mapping::CUSTOMER;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::controller::has_duplicate;
use crate::entity::{
    CONTRACT, LICENSE, amount, created_at, customer_label, due_date, new_contract,
};
use crate::form::{CONTRACT_API_FORM, INCLUDE_LICENSE, LICENSE_API_FORM};
use crate::query::{ContractQuery, license_query};
use crate::{DELETE, DELETE_LICENSES, EDIT, EDIT_LICENSES, VIEW, VIEW_LICENSES, repository};

const CONTRACTS: &str = "KimaiPlugin\\ContractsBundle\\API\\ContractController";
const LICENSES: &str = "KimaiPlugin\\ContractsBundle\\API\\LicenseController";
/// `BaseApiController::DATE_ONLY_FORMAT`.
const DATE_ONLY_FORMAT: &str = "yyyy-MM-dd";
const DAY: &str = "Y-m-d";

pub(crate) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let class = |name, [list, get, create, change, delete]: [Body; 5]| {
        let id = || vec![Parameter::new("id").typed("int")];
        Class::new(name)
            .with_method(action(services, name, "cgetAction", vec![], list))
            .with_method(action(services, name, "getAction", id(), get))
            .with_method(action(services, name, "postAction", vec![], create))
            .with_method(action(services, name, "patchAction", id(), change))
            .with_method(action(services, name, "deleteAction", id(), delete))
    };
    [
        class(
            CONTRACTS,
            [
                list_contracts,
                get_contract,
                create_contract,
                change_contract,
                delete_contract,
            ],
        ),
        class(
            LICENSES,
            [
                list_licenses,
                get_license,
                create_license,
                change_license,
                delete_license,
            ],
        ),
    ]
}

/// The user must have the right `API` and these.
fn check(services: &Services, permissions: &[&str]) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "API")?;
    permissions
        .iter()
        .try_for_each(|permission| deny_access_unless_granted(services, permission))
}

/// The entity of the page. PHP finds it before it checks a right.
fn entity(
    services: &Services,
    class: &str,
    arguments: &[Value],
    permissions: &[&str],
) -> Result<Object, Throwable> {
    let entity = find(services, class, arguments.get(1).map_or(0, to_int))?;
    check(services, permissions)?;
    Ok(entity)
}

fn formatted(date: Option<DateTimeImmutable>, format: &str) -> Value {
    date.map_or(Value::Null, |date| date.format(format).into())
}

fn day(entity: &Object, property: &str) -> Result<Value, Thrown> {
    Ok(formatted(date_of(&read(entity, property)?), DAY))
}

/// The id of another entity.
fn reference(entity: &Object, property: &str) -> Result<Value, Thrown> {
    let id = related(entity, property)?.as_ref().map(id_of).transpose()?;
    Ok(id.flatten().map_or(Value::Null, Value::Int))
}

/// A contract as the serializer writes it: the values of methods come first.
fn contract_data(contract: &Object) -> Result<Value, Thrown> {
    let value = |name| read(contract, name);
    let data = php_array![
        "customer" => reference(contract, "customer")?,
        "customer_label" => customer_label(contract)?,
        "due_date" => formatted(due_date(contract)?, DAY),
        "license" => reference(contract, "license")?,
        "created_at" => formatted(created_at(contract)?, "Y-m-d\\TH:i:s"),
        "id" => value("id")?,
        "customer_name" => value("customerName")?,
        "name" => value("name")?,
        "comment" => value("comment")?,
        "start" => day(contract, "start")?,
        "end" => day(contract, "end")?,
        "visible" => value("visible")?,
        "price" => amount(contract, "price")?,
        "term_months" => value("termMonths")?,
        "last_invoice_date" => day(contract, "lastInvoiceDate")?,
        "invoice_by_email" => value("invoiceByEmail")?,
        "external_id" => value("externalId")?,
    ];
    Ok(data.into())
}

/// A licence as the serializer writes it.
fn license_data(license: &Object) -> Result<Value, Thrown> {
    let value = |name| read(license, name);
    let data = php_array![
        "id" => value("id")?,
        "name" => value("name")?,
        "vendor" => value("vendor")?,
        "purchase_price" => amount(license, "purchasePrice")?,
        "currency" => value("currency")?,
        "term_months" => value("termMonths")?,
        "renewal_date" => day(license, "renewalDate")?,
        "cancelled_date" => day(license, "cancelledDate")?,
    ];
    Ok(data.into())
}

/// The id in a parameter. The result is `Err` if there is no such entity.
fn known_id(
    services: &Services,
    class: &str,
    id: Option<i64>,
) -> Result<Result<Option<i64>, ()>, Throwable> {
    let Some(id) = id else {
        return Ok(Ok(None));
    };
    let manager = services.database.manager().map_err(throwable)?;
    let found = find_by_ids(manager, class, &[id], &[]).map_err(throwable)?;
    Ok(if found.is_empty() {
        Err(())
    } else {
        Ok(Some(id))
    })
}

/// `cgetAction()` of the contracts.
fn list_contracts(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, &[VIEW])?;
    let parameters = Parameters::of_query(request);
    let mut query = ContractQuery::default();
    let columns = &[
        "customer",
        "name",
        "comment",
        "start",
        "end",
        "price",
        "term_months",
        "last_invoice_date",
        "due_date",
        "created_at",
    ];
    base_query(&parameters, &mut query.base, columns)?;
    query.visibility = visibility(&parameters)?;
    let customer = known_id(services, CUSTOMER, parameters.number("customer")?)?;
    let license = known_id(services, LICENSE, parameters.number("license")?)?;
    query.term_months = parameters.number("term_months")?;
    let until = parameters.filled("due_until", Rule::Day)?;
    query.due_until =
        until.and_then(|until| DateTimeImmutable::create_from_format("!Y-m-d", &until, None).ok());
    query.external_id = parameters.filled("external_id", Rule::Any)?;
    let (Ok(customer), Ok(license)) = (customer, license) else {
        return response(&PhpArray::new().into());
    };
    (query.customer, query.license) = (customer, license);
    let database = &services.database;
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |_| repository::contracts(database, &query),
        |_| repository::contract_page(database, &query),
    )?;
    listed.render(|contract| contract_data(contract).map_err(throwable))
}

fn render_contract(contract: &Object) -> Result<Response, Throwable> {
    response(&contract_data(contract).map_err(throwable)?)
}

/// `getAction($contract)`.
fn get_contract(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    render_contract(&entity(services, CONTRACT, arguments, &[VIEW])?)
}

/// `saveFromRequest($contract, $request)`.
fn save_contract(
    services: &Arc<Services>,
    request: &RequestHandle,
    contract: &Object,
) -> Result<Response, Throwable> {
    let options = php_array![
        "date_format" => DATE_ONLY_FORMAT,
        INCLUDE_LICENSE => services.is_granted(VIEW_LICENSES)?,
    ];
    let form = submitted(
        services,
        request,
        CONTRACT_API_FORM,
        contract,
        options,
        Missing::Keep,
    )?;
    if form.is_valid().map_err(throwable)? {
        has_duplicate(services, request, &form, contract)?;
    }
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    repository::save_contract(&services.database, contract).map_err(throwable)?;
    render_contract(contract)
}

/// `postAction()` of the contracts.
fn create_contract(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, &[VIEW, EDIT])?;
    save_contract(services, request, &new_contract().map_err(throwable)?)
}

/// `patchAction($contract)`.
fn change_contract(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let contract = entity(services, CONTRACT, arguments, &[VIEW, EDIT])?;
    save_contract(services, request, &contract)
}

/// `deleteAction($contract)`.
fn delete_contract(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let contract = entity(services, CONTRACT, arguments, &[VIEW, DELETE])?;
    services.database.remove(&contract).map_err(throwable)?;
    no_content()
}

/// `cgetAction()` of the licences.
fn list_licenses(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, &[VIEW_LICENSES])?;
    let parameters = Parameters::of_query(request);
    let mut query = license_query();
    let columns = &[
        "name",
        "vendor",
        "purchase_price",
        "term_months",
        "renewal_date",
    ];
    base_query(&parameters, &mut query, columns)?;
    let database = &services.database;
    let listed = Listed::find(
        services,
        &parameters,
        query.page,
        |_| repository::licenses(database, &query),
        |_| repository::license_page(database, &query),
    )?;
    listed.render(|license| license_data(license).map_err(throwable))
}

fn render_license(license: &Object) -> Result<Response, Throwable> {
    response(&license_data(license).map_err(throwable)?)
}

/// `getAction($license)`.
fn get_license(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    render_license(&entity(services, LICENSE, arguments, &[VIEW_LICENSES])?)
}

/// `saveFromRequest($license, $request)`.
fn save_license(
    services: &Arc<Services>,
    request: &RequestHandle,
    license: &Object,
) -> Result<Response, Throwable> {
    let options = php_array!["date_format" => DATE_ONLY_FORMAT];
    let keep = Missing::Keep;
    let form = submitted(services, request, LICENSE_API_FORM, license, options, keep)?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    services.database.store(license).map_err(throwable)?;
    render_license(license)
}

/// `postAction()` of the licences.
fn create_license(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, &[VIEW_LICENSES, EDIT_LICENSES])?;
    let license = construct(LICENSE, &[]).map_err(throwable)?;
    save_license(services, request, &license)
}

/// `patchAction($license)`.
fn change_license(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let permissions = [VIEW_LICENSES, EDIT_LICENSES];
    let license = entity(services, LICENSE, arguments, &permissions)?;
    save_license(services, request, &license)
}

/// `deleteAction($license)`.
fn delete_license(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let permissions = [VIEW_LICENSES, DELETE_LICENSES];
    let license = entity(services, LICENSE, arguments, &permissions)?;
    services.database.remove(&license).map_err(throwable)?;
    no_content()
}
