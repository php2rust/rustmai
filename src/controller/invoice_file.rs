//! `src/Invoice/InvoiceService.php` and `src/Invoice/Renderer/*.php`: makes
//! and stores the file of an invoice.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_http_foundation::binary_file_response::{self, FileArgument};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::header_utils::DISPOSITION_ATTACHMENT;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::pdf_export::{convert, pdf_response};
use super::timesheet_export::attachment;
use super::timesheet_form::find;
use super::{Locales, render_view_in};
use crate::doctrine::entity::{id, read, read_text, related, write};
use crate::doctrine::mapping::{INVOICE, USER};
use crate::error::{message, throwable};
use crate::export::FileFormat;
use crate::invoice::archive::Archive;
use crate::invoice::document::{self, Document, Renderer};
use crate::invoice::entity::save as save_invoice;
use crate::invoice::model::{Model, Query};
use crate::invoice::view::view;
use crate::invoice::{docx, number, ods, xlsx};
use crate::pdf::{Margins, Options, Space};
use crate::plugin::{Kind, Moment, Subject, plugins};
use crate::repository::timesheet;
use crate::services::Services;
use crate::timesheet::record::Timesheet;
use crate::user::User;
use crate::user::service::add_default_preferences;

/// The value of the header `Content-Type` of a Word file.
const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// The files of the stored invoices.
pub(crate) fn archive(services: &Services) -> Archive {
    Archive::new(&services.config().data_dir)
}

/// The file of an invoice.
pub(crate) struct File {
    /// The name without the extension.
    name: String,
    renderer: Renderer,
    content: Vec<u8>,
}

impl File {
    /// The name in the archive.
    fn stored_name(&self) -> String {
        let extension = match self.renderer {
            Renderer::Html => "html",
            Renderer::Pdf => "pdf",
            Renderer::Word => "docx",
            Renderer::Workbook => "xlsx",
            Renderer::OpenWorkbook => "ods",
        };
        format!("{}.{extension}", self.name)
    }

    /// The name of the file, which a page does not have, and the content.
    pub(crate) fn into_parts(self) -> (Option<String>, Vec<u8>) {
        let name = self.stored_name();
        let name = (self.renderer != Renderer::Html).then_some(name);
        (name, self.content)
    }

    /// The answer that shows the file. The browser stores a Word document or
    /// a workbook.
    pub(super) fn response(self, disposition: &str) -> Result<Response, Throwable> {
        let name = self.stored_name();
        match self.renderer {
            Renderer::Html => {
                let headers = [("Content-Type", "text/html; charset=UTF-8")];
                let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
                Response::new(Some(self.content), 200, headers).map_err(throwable)
            }
            Renderer::Pdf => pdf_response(self.content, &self.name, disposition),
            Renderer::Word => attachment(self.content, &name, WORD),
            // The original uses this type for both kinds of workbooks.
            Renderer::Workbook | Renderer::OpenWorkbook => {
                attachment(self.content, &name, FileFormat::Xlsx.content_type())
            }
        }
    }
}

/// The document that the template names. `unknown` is the start of the error
/// if there is no such document.
fn document_of(
    services: &Services,
    model: &Model<'_>,
    unknown: &str,
) -> Result<Document, Throwable> {
    let name = read_text(&model.template, "renderer").map_err(throwable)?;
    let document = document::find(&services.config().invoice_document_dir, &name);
    document.ok_or_else(|| message(format!("{unknown}: {name}")))
}

/// `$renderer->render($document, $model)`.
fn fill(
    services: &Services,
    request: &RequestHandle,
    model: &Model<'_>,
    document: &Document,
    renderer: Renderer,
) -> Result<File, Throwable> {
    let values = model.values().map_err(throwable)?;
    let lines = model.items.iter().map(|item| model.item_values(item));
    let lines = lines.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    let name = model.filename().map_err(throwable)?;
    let pictures = || {
        let pictures = plugins()
            .iter()
            .map(|plugin| plugin.invoice_pictures(model));
        let pictures = pictures.collect::<Result<Vec<_>, _>>();
        pictures
            .map(|pictures| pictures.concat())
            .map_err(throwable)
    };
    let content = match renderer {
        Renderer::Word => {
            let source = source(document)?;
            docx::render(&source, &values, &lines, &pictures()?).map_err(throwable)?
        }
        Renderer::Workbook | Renderer::OpenWorkbook => {
            let source = source(document)?;
            let title = read_text(&model.template, "title").map_err(throwable)?;
            let render = if renderer == Renderer::Workbook {
                xlsx::render
            } else {
                ods::render
            };
            render(&source, &title, &values, &lines, &pictures()?).map_err(throwable)?
        }
        Renderer::Html | Renderer::Pdf => {
            let language = read_text(&model.template, "language").map_err(throwable)?;
            let locales = Locales {
                texts: language,
                formats: Some(model.format_language.clone()),
            };
            let parameters = php_array![
                "model" => view(model).map_err(throwable)?,
                "invoice" => values,
                "entries" => PhpArray::list(lines.into_iter().map(Value::Array)),
            ];
            let html =
                render_view_in(services, request, locales, &document.template(), parameters)?;
            if renderer == Renderer::Html {
                html
            } else {
                let margins = Margins {
                    top: 12.0,
                    bottom: 8.0,
                    ..Margins::default()
                };
                let options = Options {
                    margins,
                    space: Space::Padded,
                    ..Options::default()
                };
                convert(&html, &options)?
            }
        }
    };
    let mut file = File {
        name,
        renderer,
        content,
    };
    for plugin in plugins() {
        let change = plugin.after_invoice(model, document, &mut file.content);
        change.map_err(throwable)?;
    }
    Ok(file)
}

/// The content of a file for Word or Excel.
fn source(document: &Document) -> Result<Vec<u8>, Throwable> {
    let content = document.content().map_err(throwable)?;
    content.ok_or_else(|| message(format!("There is no file: {}", document.name)))
}

/// Finds the renderer and dispatches `InvoicePreRenderEvent`.
fn prepare(model: &mut Model<'_>, document: &Document) -> Result<Renderer, Throwable> {
    let renderer = document.renderer().ok_or_else(|| {
        let name = document.id();
        message(format!("Cannot render invoice: {name} ({})", document.name))
    })?;
    for plugin in plugins() {
        plugin.before_invoice(model, document).map_err(throwable)?;
    }
    Ok(renderer)
}

/// `renderInvoice($model, $dispatcher, true)`.
pub(crate) fn preview(
    services: &Services,
    request: &RequestHandle,
    model: &mut Model<'_>,
) -> Result<File, Throwable> {
    let unknown = "Please adjust your invoice template, the renderer is invalid";
    let document = document_of(services, model, unknown)?;
    let renderer = prepare(model, &document)?;
    fill(services, request, model, &document, renderer)
}

/// `setModel($model)`: the invoice for the database.
fn entity(model: &Model<'_>, file: &str) -> Result<Object, Throwable> {
    let user = model.user.clone();
    let user = user.ok_or_else(|| message("Missing invoice user"))?;
    let store_values = || -> Result<Object, Thrown> {
        let setting = |name: &str| read(&model.template, name);
        let zone = model.date.get_timezone();
        let invoice = construct(INVOICE, &[])?;
        for (name, value) in [
            ("customer", Value::Object(model.customer.clone())),
            ("user", Value::Object(user)),
            ("total", model.sums.total.into()),
            ("tax", model.sums.tax.into()),
            ("invoiceNumber", model.number()?.into()),
            ("currency", model.currency()?.into()),
            ("createdAt", DateTime::object(model.date.clone())),
            ("timezone", zone.get_name().into()),
            ("dueDays", setting("dueDays")?),
            ("vat", setting("vat")?),
            ("invoiceFilename", file.into()),
        ] {
            write(&invoice, name, value)?;
        }
        Ok(invoice)
    };
    store_values().map_err(throwable)
}

/// `createInvoice($model, $dispatcher)`: stores the file and the invoice, and
/// marks the records as exported. A customer without a template gets the one of
/// the invoice, but only in the memory, as in Kimai: Doctrine does not store a
/// customer without `persist()` (`DEFERRED_EXPLICIT`).
pub(crate) fn create(
    services: &Services,
    request: &RequestHandle,
    model: &mut Model<'_>,
) -> Result<Object, Throwable> {
    let database = &services.database;
    let document = document_of(services, model, "Unknown invoice document")?;
    let renderer = prepare(model, &document)?;
    let number = model.number().map_err(throwable)?;
    if number::exists(database, number).map_err(throwable)? {
        let text = format!("Invoice number \"{number}\" already existing");
        return Err(message(text));
    }
    let file = fill(services, request, model, &document, renderer)?;
    let name = file.stored_name();
    let archive = archive(services);
    archive.store(&name, &file.content).map_err(throwable)?;

    let invoice = entity(model, &name)?;
    let customer = &model.customer;
    let own = related(customer, "invoiceTemplate").map_err(throwable)?;
    if own.is_none() {
        let template = Value::Object(model.template.clone());
        write(customer, "invoiceTemplate", template).map_err(throwable)?;
    }
    if let Err(error) = save_invoice(database, &invoice, None) {
        // Without the invoice, nobody can delete the file.
        archive.remove(&name).map_err(throwable)?;
        return Err(throwable(error));
    }
    let ids = model.records.iter().map(|record| id(record.object()));
    let ids = ids.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    timesheet::set_exported(database, &ids).map_err(throwable)?;
    let subject = Subject::new(database, Kind::Invoice, &invoice);
    subject.notify(Moment::Create).map_err(throwable)?;
    Ok(invoice)
}

/// `createModel($query)`: the invoice for one customer.
pub(crate) fn model<'a>(
    services: &'a Services,
    user: &User,
    query: &Query,
    customer: Object,
) -> Result<Model<'a>, Throwable> {
    let mut query = query.clone();
    query.records.customers = vec![id(&customer).map_err(throwable)?];
    let records = timesheet::find_all(&services.database, &query.records).map_err(throwable)?;
    let records = records.into_iter().map(Timesheet::from_object).collect();
    model_with(services, user, query, customer, records)
}

/// `createEmptyModel($query)` with the records.
fn model_with<'a>(
    services: &'a Services,
    user: &User,
    query: Query,
    customer: Object,
    records: Vec<Timesheet>,
) -> Result<Model<'a>, Throwable> {
    let entity = find(services, USER, user.id())?;
    if services.current_user()?.map(|user| user.id()) == Some(user.id()) {
        // `UserProfileSubscriber` prepares the signed-in user.
        add_default_preferences(&services.configuration, &entity).map_err(throwable)?;
    }
    let sources = (&*services.database, &services.configuration);
    Model::new(sources, customer, Some(entity), query, records).map_err(throwable)
}

/// `createModels($query)`: an invoice for each visible customer that has
/// records, by the names of the customers.
pub(super) fn models<'a>(
    services: &'a Services,
    user: &User,
    query: &Query,
) -> Result<Vec<Model<'a>>, Throwable> {
    let records = timesheet::find_all(&services.database, &query.records).map_err(throwable)?;
    let mut groups: BTreeMap<(String, i64), (Object, Vec<Timesheet>)> = BTreeMap::new();
    for record in records {
        let record = Timesheet::from_object(record);
        let project = record.project().map_err(throwable)?;
        let customer = project.map(|project| related(&project, "customer"));
        let Some(customer) = customer.transpose().map_err(throwable)?.flatten() else {
            continue;
        };
        if !read(&customer, "visible").map_err(throwable)?.is_truthy() {
            continue;
        }
        let name = read_text(&customer, "name").map_err(throwable)?;
        let key = (name, id(&customer).map_err(throwable)?);
        let (_, records) = groups.entry(key).or_insert_with(|| (customer, Vec::new()));
        records.push(record);
    }
    let models = groups.into_iter().map(|((_, id), (customer, records))| {
        let mut query = query.clone();
        query.records.customers = vec![id];
        model_with(services, user, query, customer, records)
    });
    models.collect()
}

/// `downloadAction($invoice)` of the page and of the API.
pub(super) fn download(services: &Services, invoice: &Object) -> Result<Response, Throwable> {
    let name = read_text(invoice, "invoiceFilename").map_err(throwable)?;
    let Some(path) = archive(services).find(&name) else {
        let id = id(invoice).map_err(throwable)?;
        let text = format!("Invoice file could not be found for invoice ID \"{id}\"");
        return Err(HttpException::not_found(HttpArgs::message(text)).throwable());
    };
    send_file(&path, &name)
}

/// `file($file, $fileName)`: a stored file that the browser stores.
pub fn send_file(path: &std::path::Path, name: &str) -> Result<Response, Throwable> {
    let file = FileArgument::Path(path.as_os_str().as_encoded_bytes().to_vec());
    let headers = Vec::<(&str, &str)>::new();
    let response = binary_file_response::new(file, 200, headers, true, None, false, true);
    let mut response = response.map_err(throwable)?;
    response
        .set_content_disposition(DISPOSITION_ATTACHMENT.as_bytes(), name.as_bytes(), b"")
        .map_err(throwable)?;
    Ok(response)
}

/// `deleteInvoice($invoice)`: deletes the file too.
pub(super) fn delete(services: &Services, invoice: &Object) -> Result<(), Throwable> {
    let name = read_text(invoice, "invoiceFilename").map_err(throwable)?;
    archive(services).remove(&name).map_err(throwable)?;
    let subject = Subject::new(&services.database, Kind::Invoice, invoice);
    subject.notify(Moment::Delete).map_err(throwable)?;
    services.database.remove(invoice).map_err(throwable)
}
