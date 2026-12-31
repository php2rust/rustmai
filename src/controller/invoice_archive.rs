//! The pages of `src/Controller/InvoiceController.php` for the stored
//! invoices.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::{flash_thrown, now, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error, is_sent};
use super::invoice::{CLASS, deny_access, has_token, page_setup};
use super::search::{handle_search, query_object};
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted_on, flash, invoice_file, redirect_to_route, render,
    url,
};
use crate::doctrine::entity::{id, read, read_text, write};
use crate::doctrine::mapping::INVOICE;
use crate::error::throwable;
use crate::export::entity::{Extra, INVOICE_COLUMNS};
use crate::form::invoice::INVOICE_EDIT_FORM;
use crate::form::toolbar::invoice::{self as toolbar, INVOICE_ARCHIVE_TOOLBAR_FORM};
use crate::invoice::entity::{PAID, change_status, save as save_invoice};
use crate::own_field::{self, Location, Owner};
use crate::repository::invoice::{self, InvoiceArchiveQuery};
use crate::services::Services;

const ROUTE: &str = "admin_invoice_list";
/// `getSearchName($query)`.
const QUERY: &str = "InvoiceArchiveQuery";

pub(super) fn add_methods(services: &Arc<Services>, class: Class) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let number = |name| Parameter::new(name).typed("int");
    let status = Parameter::new("status").typed("string");
    class
        .with_method(action("markPaidAction", vec![number("id")], mark_paid))
        .with_method(action(
            "changeStatusAction",
            vec![number("id"), status],
            set_status,
        ))
        .with_method(action("editAction", vec![number("id")], edit))
        .with_method(action("downloadAction", vec![number("id")], download))
        .with_method(action("showInvoicesAction", vec![number("page")], list))
        .with_method(action("exportAction", vec![], export))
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

/// `createInvoiceEditForm($invoice)`.
fn edit_form(
    services: &Services,
    request: &RequestHandle,
    invoice: &Object,
) -> Result<FormRef, Throwable> {
    own_field::load(&services.configuration, invoice).map_err(throwable)?;
    let id = id(invoice).map_err(throwable)?;
    let options = php_array![
        "action" => url(services, "admin_invoice_edit", php_array!["id" => id])?,
        "method" => "POST",
    ];
    services
        .form_factory(request, &signed_in(services)?)?
        .create(INVOICE_EDIT_FORM, Value::Object(invoice.clone()), options)
        .map_err(throwable)
}

/// The page with the form.
fn show(
    services: &Services,
    request: &RequestHandle,
    invoice: Object,
    form: &FormRef,
) -> Result<Response, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup("invoices").value(),
        "invoice" => Value::Object(invoice),
        "form" => view_object(&view),
    ];
    render(
        services,
        request,
        "invoice/invoice_edit.html.twig",
        parameters,
    )
}

/// `markPaidAction($invoice)`: the form with the date of today. Nothing is
/// stored before the user sends the form.
fn mark_paid(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "edit_invoice")?;
    if read(&invoice, "paymentDate").map_err(throwable)?.is_null() {
        let today = DateTime::object(now(&signed_in(services)?)?);
        write(&invoice, "paymentDate", today)
            .and_then(|()| change_status(&invoice, PAID))
            .map_err(throwable)?;
    }
    let form = edit_form(services, request, &invoice)?;
    show(services, request, invoice, &form)
}

/// `changeStatusAction($invoice, $status)`.
fn set_status(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "edit_invoice")?;
    if !has_token(services, request, "invoice.status")? {
        flash_error(request, "", "action.csrf.error")?;
        return redirect_to_route(services, request, ROUTE);
    }
    let status = arguments.get(2).and_then(Value::to_php_string);
    let status = status.unwrap_or_default().to_string_lossy().into_owned();
    let previous = read_text(&invoice, "status").map_err(throwable)?;
    let stored = change_status(&invoice, &status)
        .and_then(|()| save_invoice(&services.database, &invoice, Some(&previous)));
    match stored {
        Ok(()) => flash(request, "success", UPDATE_SUCCESS)?,
        Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
    }
    redirect_to_route(services, request, ROUTE)
}

/// `editAction($invoice)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = granted(services, arguments, "edit_invoice")?;
    let previous = read_text(&invoice, "status").map_err(throwable)?;
    let form = edit_form(services, request, &invoice)?;
    if is_sent(request, &form)? {
        match save_invoice(&services.database, &invoice, Some(&previous)) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    show(services, request, invoice, &form)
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

/// `getArchiveToolbarForm($query)`.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &InvoiceArchiveQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        "method" => "GET",
        "attr" => php_array!["id" => "invoice-archive-form"],
    ];
    let data = toolbar::archive_data(query);
    factory
        .create_named("", INVOICE_ARCHIVE_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The invoice that the browser stores after the page has loaded.
fn requested(services: &Services, request: &RequestHandle) -> Result<Value, Throwable> {
    let id = request.with(|request| request.query().all().get(&Key::from("id")).cloned());
    let Some(id) = id.filter(|id| !id.is_null()) else {
        return Ok(Value::Null);
    };
    let manager = services.database.manager().map_err(throwable)?;
    let invoice = run_now(manager.find(INVOICE, Value::Int(to_int(&id)))).map_err(throwable)?;
    let invoice = invoice.map_or(Value::Null, Value::Object);
    if !invoice.is_null() && !services.is_granted_on("view_invoice", &invoice)? {
        let id = to_int(&id);
        let message = format!("User tried to download invoice: {id}");
        return Err(throwable(SecurityError::access_denied(message)));
    }
    Ok(invoice)
}

/// The columns of the list.
fn columns(fields: &[Object]) -> Result<Columns, Thrown> {
    let mut columns = Columns::default();
    let unsorted = |class: &str| php_array!["class" => class, "orderBy" => false];
    let titled = |class: &str, title: &str| php_array!["class" => class, "title" => title, "orderBy" => false];
    let avatar = php_array![
        "class" => "text-nowrap w-avatar d-none d-md-table-cell",
        "title" => false,
        "orderBy" => false,
    ];
    columns.add_column("avatar", avatar);
    columns.add(
        "date",
        "d-none d-sm-table-cell text-nowrap w-min",
        SortBy::Name,
    );
    columns.add_column("user", unsorted("d-none text-nowrap w-min"));
    columns.add_column("customer", unsorted("alwaysVisible text-nowrap"));
    columns.add_with_title("comment", "d-none", "description");
    columns.add_fields(fields)?;
    let number = php_array![
        "class" => "d-none d-md-table-cell w-min",
        "title" => "invoice.number",
        "orderBy" => "invoice.number",
    ];
    columns.add_column("invoice_number", number);
    let due_date = titled("d-none w-min", "invoice.due_days");
    columns.add_column("due_date", due_date);
    let payment_date = titled("d-none w-min", "invoice.payment_date");
    columns.add_column("payment_date", payment_date);
    columns.add("status", "d-none d-sm-table-cell w-min", SortBy::Name);
    let subtotal = titled("d-none text-end w-min", "invoice.subtotal");
    columns.add_column("subtotal", subtotal);
    columns.add_with_title("tax", "d-none text-end w-min", "invoice.tax");
    let class = "d-none d-md-table-cell text-end w-min";
    columns.add("total_rate", class, SortBy::Name);
    columns.add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `showInvoicesAction($page)`: the list.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let download = requested(services, request)?;
    let user = signed_in(services)?;
    let mut query = InvoiceArchiveQuery::new(services.viewer(&user)?);
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply_archive(&form, &mut query).map_err(throwable)?;
    }

    let manager = services.database.manager().map_err(throwable)?;
    let result = invoice::find(manager, &query).map_err(throwable)?;
    let fields = own_field::columns(Owner::Invoice, Location::List).map_err(throwable)?;
    let table = DataTable {
        name: "invoices",
        query: query_object(
            "App\\Repository\\Query\\InvoiceArchiveQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some(ROUTE),
        reload_events: "kimai.invoiceUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(&fields).map_err(throwable)?,
    };
    let page = page_setup("all_invoices").with_actions("invoice_archive");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "download" => download,
        "metaColumns" => super::entity_pages::list(fields),
    ];
    render(services, request, "invoice/listing.html.twig", parameters)
}

/// `exportAction()`: a workbook with all invoices that the search finds.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let user = signed_in(services)?;
    let mut query = InvoiceArchiveQuery::new(services.viewer(&user)?);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    toolbar::apply_archive(&form, &mut query).map_err(throwable)?;

    let manager = services.database.manager().map_err(throwable)?;
    let invoices = invoice::find_all(manager, &query).map_err(throwable)?;
    entity_file(
        services,
        request,
        &INVOICE_COLUMNS,
        Extra::Fields(Owner::Invoice, Location::List),
        &invoices,
        "invoices",
    )
}
