//! The pages of `src/Controller/InvoiceController.php` for the templates and
//! for the documents that they use.

use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use std::{env, fs, io};

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object as form_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_pages::{flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error, is_sent};
use super::invoice::{CLASS, deny_access, page_setup};
use super::invoice_file::send_file;
use super::search::{Search, query_object};
use super::timesheet_export::attachment;
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, flash, locale, redirect_to_route, render, url,
};
use crate::doctrine::entity::{id_of, read_text, write};
use crate::doctrine::mapping::INVOICE_TEMPLATE;
use crate::error::throwable;
use crate::form::invoice::{INVOICE_DOCUMENT_UPLOAD_FORM, INVOICE_TEMPLATE_FORM};
use crate::invoice::document::{self, Document, DocumentName};
use crate::invoice::template::duplicate;
use crate::own_field;
use crate::plugin::plugins;
use crate::repository::invoice::{all_templates, templates};
use crate::repository::query::{BaseQuery, Order};
use crate::services::Services;
use crate::twig::object::view_object;

const ROUTE: &str = "admin_invoice_template";
const UPLOAD_ROUTE: &str = "admin_invoice_document_upload";
/// The title of the pages.
const TITLE: &str = "admin_invoice_template.title";
const PERMISSION: &str = "manage_invoice_template";
const UPLOAD_PERMISSION: &str = "upload_invoice_template";
/// `getMaximumAllowedDocuments()`.
const MAX_DOCUMENTS: usize = 99;

pub(super) fn add_methods(services: &Arc<Services>, class: Class) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let number = |name| vec![Parameter::new(name).typed("int")];
    let document = vec![Parameter::new("document").typed("string")];
    class
        .with_method(action("listTemplateAction", number("page"), list))
        .with_method(action("editTemplateAction", number("id"), edit))
        .with_method(action("copyTemplateAction", number("id"), copy))
        .with_method(action("createTemplateAction", vec![], create))
        .with_method(action("downloadDocument", document, download))
        .with_method(action("uploadDocumentAction", vec![], upload))
}

/// The columns of the list.
fn columns() -> Columns {
    let mut columns = Columns::default();
    let titled =
        |title: &str| php_array!["class" => "d-none", "orderBy" => false, "title" => title];
    columns.add("name", "alwaysVisible", SortBy::Nothing);
    columns.add("title", "d-none text-nowrap", SortBy::Nothing);
    columns.add_column("company", titled("sending_company"));
    for name in ["vat_id", "tax_rate", "due_days"] {
        columns.add(name, "d-none text-nowrap", SortBy::Nothing);
    }
    columns.add("address", "d-none", SortBy::Nothing);
    columns.add("contact", "d-none", SortBy::Nothing);
    for (name, title, domain) in [
        ("calculator", "invoice_calculator", "invoice-calculator"),
        ("renderer", "invoice_renderer", "invoice-renderer"),
    ] {
        let mut column = titled(title);
        column.insert("translation_domain", domain.into());
        columns.add_column(name, column);
    }
    columns.add("language", "d-none text-nowrap", SortBy::Nothing);
    columns.add("actions", "actions", SortBy::Name);
    columns
}

/// `listTemplateAction($page)`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, PERMISSION)?;
    let mut query = BaseQuery::new("id", Order::Ascending);
    query.page = arguments.get(1).map_or(1, to_int).max(1);
    let manager = services.database.manager().map_err(throwable)?;
    let result = templates(manager, &query).map_err(throwable)?;
    let class = "App\\Repository\\Query\\BaseQuery";
    let table = DataTable {
        name: "invoice_template",
        query: query_object(class, &query, 0, &Search::default()),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some(ROUTE),
        reload_events: "kimai.invoiceTemplateUpdate",
        search_form: None,
        batch_form: None,
        columns: columns(),
    };
    let page = page_setup(TITLE).with_actions("invoice_templates");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
    ];
    render(services, request, "invoice/templates.html.twig", parameters)
}

/// `renderTemplateForm($template)`: the form for a new or a stored template.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    template: &Object,
) -> Result<Response, Throwable> {
    own_field::load(&services.configuration, template).map_err(throwable)?;
    let action = match id_of(template).map_err(throwable)? {
        Some(id) => url(
            services,
            "admin_invoice_template_edit",
            php_array!["id" => id],
        )?,
        None => url(services, "admin_invoice_template_create", PhpArray::new())?,
    };
    let options = php_array!["action" => action, "method" => "POST"];
    let value = Value::Object(template.clone());
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(INVOICE_TEMPLATE_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(template) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup(TITLE).value(),
        "template" => value,
        "form" => form_object(&view),
    ];
    render(
        services,
        request,
        "invoice/template_edit.html.twig",
        parameters,
    )
}

/// The template of the argument, if the user can change the templates.
fn granted(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let template = find(services, INVOICE_TEMPLATE, id)?;
    deny_access(services)?;
    deny_access_unless_granted(services, PERMISSION)?;
    Ok(template)
}

/// `editTemplateAction($template)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    save(services, request, &granted(services, arguments)?)
}

/// `copyTemplateAction($copyFrom)`.
fn copy(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let template = granted(services, arguments)?;
    save(services, request, &duplicate(&template).map_err(throwable)?)
}

/// `createTemplateAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, PERMISSION)?;
    let template = construct(INVOICE_TEMPLATE, &[]).map_err(throwable)?;
    write(&template, "language", locale(request).into()).map_err(throwable)?;
    save(services, request, &template)
}

/// `downloadDocument($document)`: only a document that a user uploaded.
fn download(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, UPLOAD_PERMISSION)?;
    let id = arguments.get(1).and_then(Value::to_php_string);
    let id = id.unwrap_or_default().to_string_lossy().into_owned();
    let (documents, _) = shown_documents(&services.config().invoice_document_dir);
    let document = documents.into_iter().find(|document| document.id() == id);
    let document = document.ok_or_else(|| {
        let arguments = HttpArgs::message(format!("Unknown document: {id}"));
        HttpException::not_found(arguments).throwable()
    })?;
    if let Some(path) = document.path() {
        return send_file(path, &document.name);
    }
    let content = document.content().map_err(throwable)?;
    attachment(
        content.unwrap_or_default(),
        &document.name,
        "text/html; charset=UTF-8",
    )
}

/// `InvoiceDocumentsEvent`: the documents that are not of this program, and how
/// many there can be.
fn shown_documents(directory: &Path) -> (Vec<Document>, usize) {
    let (mut documents, mut maximum) = (document::custom(directory), MAX_DOCUMENTS);
    for plugin in plugins() {
        plugin.change_invoice_documents(&mut documents, &mut maximum);
    }
    (documents, maximum)
}

/// The time of the last change, in seconds.
fn last_change(path: &Path) -> io::Result<i64> {
    let time = fs::metadata(path)?.modified()?;
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(seconds.try_into().unwrap_or(i64::MAX))
}

/// The rows with the uploaded documents, each with the template that uses it.
fn rows(services: &Services, documents: &[Document]) -> Result<PhpArray, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let mut used = PhpArray::new();
    for template in all_templates(manager).map_err(throwable)? {
        let name = read_text(&template, "renderer").map_err(throwable)?;
        used.insert(name.as_str(), Value::Object(template));
    }
    let rows = documents.iter().map(|document| {
        let template = used.get(&Key::from(document.id())).cloned();
        // The document of a plugin is a part of the program.
        let time = match document.path() {
            Some(path) => last_change(path),
            None => env::current_exe().and_then(|program| last_change(&program)),
        };
        let time = time.unwrap_or_default();
        let view = view_object(
            "App\\Model\\InvoiceDocument",
            [
                ("getId", document.id().into()),
                ("getName", document.name.as_str().into()),
                ("getLastChange", time.into()),
            ],
        );
        Value::Array(php_array![
            "document" => view,
            "used" => template.is_some(),
            "template" => template.unwrap_or_default(),
        ])
    });
    Ok(PhpArray::list(rows))
}

/// Why the page cannot store a file, if it cannot. Makes the directory.
fn upload_error(directory: &Path, is_full: bool) -> Option<&'static str> {
    // The check of the directory says what is wrong.
    let _ = fs::create_dir_all(directory);
    match fs::metadata(directory) {
        Ok(entry) if !entry.is_dir() => Some("error.directory_missing"),
        Ok(entry) if entry.permissions().readonly() => Some("error.directory_protected"),
        Ok(_) => is_full.then_some("invoice_document.max_reached"),
        Err(_) => Some("error.directory_missing"),
    }
}

/// Stores the file of the form. The result tells if there was one with a name
/// that a renderer knows.
fn store(request: &RequestHandle, directory: &Path, form: &FormRef) -> Result<bool, Throwable> {
    let field = form.get("document").map_err(throwable)?;
    let data = field.get_data().map_err(throwable)?;
    let file = data.as_object();
    let file = file.and_then(|file| file.downcast_ref::<UploadedFile>());
    let name = file.map(|file| {
        file.get_client_original_name()
            .to_string_lossy()
            .into_owned()
    });
    let name = name.as_deref().and_then(DocumentName::parse);
    let name = name.and_then(|name| name.stored());
    let (Some(file), Some(name)) = (file, name) else {
        flash(request, "error", "Invalid file given")?;
        return Ok(false);
    };
    let directory = directory.as_os_str().as_encoded_bytes();
    if let Err(error) = file.move_to(directory, Some(name.as_bytes())) {
        flash_error(request, &error.to_string(), "action.upload.error")?;
    }
    Ok(true)
}

/// `uploadDocumentAction()`: the uploaded documents and the form for another
/// one.
fn upload(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, UPLOAD_PERMISSION)?;
    let directory = &services.config().invoice_document_dir;
    let (documents, maximum) = shown_documents(directory);
    let error = upload_error(directory, documents.len() >= maximum);
    let options = php_array![
        "action" => url(services, UPLOAD_ROUTE, PhpArray::new())?,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(INVOICE_DOCUMENT_UPLOAD_FORM, Value::Null, options)
        .map_err(throwable)?;
    if error.is_none() && is_sent(request, &form)? && store(request, directory, &form)? {
        flash(request, "success", UPDATE_SUCCESS)?;
        return redirect_to_route(services, request, UPLOAD_ROUTE);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let texts = php_array![
        "%max%" => i64::try_from(maximum).unwrap_or(i64::MAX),
        "%dir%" => directory.to_string_lossy().as_ref(),
    ];
    let parameters = php_array![
        "page_setup" => page_setup(TITLE).value(),
        "error_replacer" => texts,
        "upload_error" => error.map_or(Value::Null, Value::from),
        "can_upload" => error.is_none(),
        "form" => form_object(&view),
        "documents" => rows(services, &documents)?,
    ];
    render(
        services,
        request,
        "invoice/document_upload.html.twig",
        parameters,
    )
}
