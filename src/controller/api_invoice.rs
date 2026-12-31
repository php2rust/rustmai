//! `src/API/InvoiceController.php`: the invoices in the API.

use std::fs;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::api_form::{Missing, refusal, save_error, submitted};
use super::api_list::{Listed, page_of_query};
use super::entity_pages::signed_in;
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, deny_access_unless_granted_on, invoice_file,
};
use crate::api::entity::invoice;
use crate::api::parameters::{Parameters, Rule};
use crate::api::{no_content, response};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{id, items, read_text, text, write};
use crate::doctrine::mapping::{CUSTOMER, INVOICE, INVOICE_TEMPLATE};
use crate::error::throwable;
use crate::form::api::INVOICE_API_EDIT_FORM;
use crate::invoice::document;
use crate::invoice::entity::{STATES, save as save_invoice};
use crate::repository::find_by_ids;
use crate::repository::invoice::{self as repository, InvoiceArchiveQuery};
use crate::services::Services;

const CLASS: &str = "App\\API\\InvoiceController";
const TEMPLATE_PERMISSION: &str = "manage_invoice_template";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let id = || vec![Parameter::new("id").typed("int")];
    let name = vec![Parameter::new("id").typed("string")];
    Class::new(CLASS)
        .with_method(action("cgetAction", vec![], list))
        .with_method(action("getAction", id(), show))
        .with_method(action("updateMetaFields", id(), change_fields))
        .with_method(action("patchAction", id(), edit))
        .with_method(action("downloadAction", id(), download))
        .with_method(action("deleteInvoice", id(), delete))
        .with_method(action("deleteDocument", name, delete_document))
        .with_method(action("deleteTemplate", id(), delete_template))
}

/// The attributes of the class.
fn deny_access(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")
}

/// The invoice of the argument, if the user has the permission for it.
fn granted(
    services: &Services,
    arguments: &[Value],
    permission: &str,
) -> Result<Object, Throwable> {
    let invoice = find(services, INVOICE, arguments.get(1).map_or(0, to_int))?;
    deny_access(services)?;
    deny_access_unless_granted_on(services, permission, &Value::Object(invoice.clone()))?;
    Ok(invoice)
}

fn bad_request(text: &str) -> Throwable {
    HttpException::bad_request(HttpArgs::message(text)).throwable()
}

fn not_found(text: String) -> Throwable {
    HttpException::not_found(HttpArgs::message(text)).throwable()
}

/// The answer with one invoice.
fn answer(entity: &Object) -> Result<Response, Throwable> {
    response(&invoice(entity).map_err(throwable)?)
}

/// `cgetAction()`: always one page.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, "view_invoice")?;
    let parameters = Parameters::of_query(request);
    let user = signed_in(services)?;
    let mut query = InvoiceArchiveQuery::new(services.viewer(&user)?);
    page_of_query(&parameters, &mut query.base)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let date = |name: &str| {
        let text = parameters.filled(name, Rule::DateTime)?;
        let date = text.map(|text| dates.date(&text));
        date.transpose().map_err(throwable)
    };
    query.begin = date("begin")?;
    query.end = date("end")?;
    query.statuses = parameters.list("status", Rule::OneOf(&STATES))?;
    let customers = parameters.list("customers", Rule::Digits)?;
    let customers = Parameters::ids_of(&customers);
    let manager = services.database.manager().map_err(throwable)?;
    for customer in find_by_ids(manager, CUSTOMER, &customers, &[]).map_err(throwable)? {
        let id = id(&customer).map_err(throwable)?;
        if !services.is_granted_on("access", &Value::Object(customer))? {
            let message = format!("Cannot access Customer: {id}");
            return Err(throwable(SecurityError::access_denied(message)));
        }
        query.customers.push(id);
    }
    let found = repository::find(manager, &query).map_err(throwable)?;
    Listed::of_page(found, query.base.page)?.render(|entity| invoice(entity).map_err(throwable))
}

/// `getAction($invoice)`.
fn show(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    answer(&granted(services, arguments, "view_invoice")?)
}

/// The name and the new value of a custom field.
fn field_change(change: &Value) -> Result<(String, Value), Throwable> {
    let Value::Array(change) = change else {
        return Err(bad_request("Invalid request, array expected"));
    };
    let value = |name: &str| change.get(&Key::from(name)).cloned();
    let (Some(name), Some(value)) = (value("name"), value("value")) else {
        let text = "Missing required parameter \"name\" or \"value\"";
        return Err(bad_request(text));
    };
    match text(&name) {
        Some(text) if matches!(name, Value::String(_)) => Ok((text, value)),
        _ => Err(bad_request("Invalid parameter \"name\", string expected")),
    }
}

/// `updateMetaFields($invoice)`. As for the other entities, only the stored
/// fields are there.
fn change_fields(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "edit_invoice")?;
    let changes = request.with(|request| request.request().all().clone());
    let fields = items(&invoice, "meta").map_err(throwable)?;
    let validator = services.meta_field_validator(request, &signed_in(services)?)?;
    for change in changes.values() {
        let (name, value) = field_change(change)?;
        let mut field = None;
        for known in &fields {
            let known_name = read_text(known, "name").map_err(throwable)?;
            if known_name.eq_ignore_ascii_case(&name) {
                field = Some((known, known_name));
                break;
            }
        }
        let missing = || not_found(format!("Unknown custom-field \"{name}\" requested"));
        let (field, known) = field.ok_or_else(missing)?;
        validator
            .check(&invoice, &known, &Value::Null, &value)
            .map_err(save_error)?;
        write(field, "value", value).map_err(throwable)?;
    }
    if !changes.is_empty() {
        save_invoice(&services.database, &invoice, None).map_err(throwable)?;
    }
    answer(&invoice)
}

/// `patchAction($invoice)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "edit_invoice")?;
    let previous = read_text(&invoice, "status").map_err(throwable)?;
    let form = submitted(
        services,
        request,
        INVOICE_API_EDIT_FORM,
        &invoice,
        PhpArray::new(),
        Missing::Keep,
    )?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    save_invoice(&services.database, &invoice, Some(&previous)).map_err(throwable)?;
    answer(&invoice)
}

/// `downloadAction($invoice)`.
fn download(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "view_invoice")?;
    invoice_file::download(services, &invoice)
}

/// `deleteInvoice($invoice)`.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "delete_invoice")?;
    invoice_file::delete(services, &invoice)?;
    no_content()
}

/// `deleteDocument($id)`: only a document that no template uses, and that
/// replaces none of this program.
fn delete_document(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, TEMPLATE_PERMISSION)?;
    let id = arguments.get(1).and_then(Value::to_php_string);
    let id = id.unwrap_or_default().to_string_lossy().into_owned();
    let document = document::find(&services.config().invoice_document_dir, &id);
    let missing = || not_found(format!("Unknown invoice document: {id}"));
    let document = document.ok_or_else(missing)?;
    if document::built_in().any(|known| known.id() == id) {
        let text = "Document is built-in and cannot be deleted.";
        return Err(bad_request(text));
    }
    let manager = services.database.manager().map_err(throwable)?;
    for template in repository::all_templates(manager).map_err(throwable)? {
        if read_text(&template, "renderer").map_err(throwable)? == id {
            return Err(bad_request("Document is used and cannot be deleted."));
        }
    }
    if let Some(path) = document.path {
        fs::remove_file(path).map_err(throwable)?;
    }
    no_content()
}

/// `deleteTemplate($template)`.
fn delete_template(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let template = find(services, INVOICE_TEMPLATE, id)?;
    deny_access(services)?;
    deny_access_unless_granted(services, TEMPLATE_PERMISSION)?;
    services.database.remove(&template).map_err(throwable)?;
    no_content()
}
