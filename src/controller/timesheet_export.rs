//! `export()` of `src/Controller/TimesheetAbstractController.php`, and
//! `src/Export/Base/HtmlRenderer.php`: a file or a page with the time records
//! that the search finds.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::binary_file_response::{self, FileArgument, TempFile};
use symfony_http_foundation::header_utils::DISPOSITION_ATTACHMENT;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::user::UserRef;
use symfony_security_core::user::user_interface::user_value;
use symfony_translation_contracts::TranslatorInterface as _;

use super::entity_pages::list;
use super::pdf_export::{PdfExport, pdf_response};
use super::search::handle_search;
use super::timesheet::{Records, new_query, toolbar_form};
use super::{deny_access_unless_granted, locale, redirect_to_route, render};
use crate::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use crate::error::{message, throwable};
use crate::export::columns::{Column, Source, columns};
use crate::export::filename::filename;
use crate::export::{
    Exporter, FileFormat, Kind, OwnExport, Table, Template, csv, find, timesheet_exporters, xlsx,
};
use crate::form::toolbar::timesheet as toolbar;
use crate::own_field::Location;
use crate::repository::query::{Order, TimesheetQuery};
use crate::repository::timesheet;
use crate::services::Services;
use crate::timesheet::record::Timesheet;
use crate::twig::object::view_object;
use crate::twig::translator::RequestTranslator;
use crate::user::User;

/// An error with a status.
fn refuse(status: i64, text: &str) -> Throwable {
    HttpException::new(status, HttpArgs::message(text)).throwable()
}

/// `exportAction($exporter)`.
pub(super) fn export(
    kind: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, &kind.permission("export"))?;
    let account = services.user()?;
    let account = account.ok_or_else(|| message("the export needs a user"))?;
    let user = User::of(&account).ok_or_else(|| message("the export needs a user"))?;

    let exporter = arguments.get(1).and_then(Value::to_php_string);
    let exporter = exporter.unwrap_or_default().to_string_lossy().into_owned();
    let exporters = timesheet_exporters(&services.database).map_err(throwable)?;
    let exporter = find(exporters, &exporter);
    let exporter = exporter.ok_or_else(|| refuse(404, "Not Found"))?;
    // Kimai forgets the user for a file with only the own records.
    let exporter = if kind.is_team() {
        exporter.for_user(user)
    } else {
        exporter
    };

    let mut query = new_query(kind, services, user)?;
    query.base.order = Order::Ascending;
    let factory = services.form_factory(request, user)?;
    let form = toolbar_form(kind, services, &*factory, &query, false)?;
    // The search of the page counts, also when it is empty, and not the
    // default search of the user.
    request
        .with_mut(|request| request.query_mut().set("performSearch", Value::Bool(true)))
        .map_err(throwable)?;
    if handle_search(services, request, user, &form, kind.search)?.is_none() {
        return redirect_to_route(services, request, kind.route);
    }
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    services.prepare_preferences(user, Location::Export)?;
    let records = timesheet::find_all(&services.database, &query).map_err(throwable)?;
    let export = Export {
        view: query_view((!kind.is_team()).then_some(&account), &query),
        query: &query,
        shows_rates: services.is_granted(&kind.permission("view_rate"))?,
        page: Page::List,
    };
    export
        .document(services, request, user, &exporter, records)?
        .response(DISPOSITION_ATTACHMENT)
}

/// The page that the browser prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    /// Only the records.
    List,
    /// The records with the sums and the budgets.
    Sums,
}

/// The result of an export.
pub(crate) enum Document {
    /// A page that has no name.
    Page(Response),
    Pdf(String, Vec<u8>),
    Spreadsheet(String, FileFormat, Vec<u8>),
}

impl Document {
    /// The answer to a request. `disposition` tells if the browser shows a PDF
    /// file or stores it.
    pub(super) fn response(self, disposition: &str) -> Result<Response, Throwable> {
        match self {
            Self::Page(page) => Ok(page),
            Self::Pdf(name, content) => pdf_response(content, &name, disposition),
            Self::Spreadsheet(name, format, content) => {
                let name = format!("{name}.{}", format.extension());
                attachment(content, &name, format.content_type())
            }
        }
    }

    /// The name of the file, if it has one, and the content.
    pub(crate) fn into_file(self) -> (Option<String>, Vec<u8>) {
        match self {
            Self::Page(page) => {
                let content = page.get_content().map(PhpString::as_bytes);
                (None, content.unwrap_or_default().to_vec())
            }
            Self::Pdf(name, content) => (Some(format!("{name}.pdf")), content),
            Self::Spreadsheet(name, format, content) => {
                (Some(format!("{name}.{}", format.extension())), content)
            }
        }
    }
}

/// What each file format needs.
pub(crate) struct Export<'a> {
    pub query: &'a TimesheetQuery,
    /// The search for a template.
    pub view: Value,
    pub shows_rates: bool,
    pub page: Page,
}

impl Export<'_> {
    /// `render($exportItems, $query)`.
    pub(crate) fn document(
        self,
        services: &Services,
        request: &RequestHandle,
        user: &User,
        exporter: &Exporter,
        records: Vec<Object>,
    ) -> Result<Document, Throwable> {
        if (&exporter.kind, self.page) == (&Kind::Print, Page::List) {
            return print(services, request, self.view, records).map(Document::Page);
        }
        let records: Vec<_> = records.into_iter().map(Timesheet::from_object).collect();
        if let Kind::Own(own) = &exporter.kind {
            let export = OwnExport {
                services,
                request,
                user,
                query: self.query,
                view: &self.view,
                records: &records,
            };
            return own.0.render(&export).map(Document::Page);
        }
        let name = file_name(services, self.query).map_err(throwable)?;
        if let Kind::Spreadsheet(format, template) = &exporter.kind {
            let columns = columns(&template.columns, self.shows_rates).map_err(throwable)?;
            let content = file(request, *format, template, columns, &records)?;
            return Ok(Document::Spreadsheet(name, *format, content));
        }
        let document = PdfExport {
            shows_rates: self.shows_rates,
            end: self.query.end.clone(),
            query: self.view,
            records: &records,
        };
        if exporter.kind == Kind::Print {
            let page = document.print(services, request, user)?;
            return Ok(Document::Page(page));
        }
        let content = document.content(services, request, user, exporter)?;
        Ok(Document::Pdf(name, content))
    }
}

/// The search for a template. Only the list of the own records has a user.
pub(crate) fn query_view(user: Option<&UserRef>, query: &TimesheetQuery) -> Value {
    let user = user.map_or(Value::Null, user_value);
    let date =
        |date: &Option<DateTimeImmutable>| date.clone().map_or(Value::Null, DateTime::object);
    view_object(
        "App\\Repository\\Query\\TimesheetQuery",
        [
            ("getUser", user),
            ("getBegin", date(&query.begin)),
            ("getEnd", date(&query.end)),
        ],
    )
}

/// `HtmlRenderer`: the page that the browser prints.
fn print(
    services: &Services,
    request: &RequestHandle,
    query: Value,
    records: Vec<Object>,
) -> Result<Response, Throwable> {
    let parameters = php_array![
        "query" => query,
        "entries" => PhpArray::list(records.into_iter().map(Value::Object)),
        "timesheetMetaFields" => list(Source::Record.fields().map_err(throwable)?),
    ];
    render(services, request, "timesheet/export.html.twig", parameters)
}

/// The name of the file. It has the name of the customer, of the project and of
/// the user if the search has only one.
pub(crate) fn file_name(services: &Services, query: &TimesheetQuery) -> Result<String, Thrown> {
    let manager = services.database.manager()?;
    let only = |class, ids: &[i64]| -> Result<Option<Object>, Thrown> {
        let [id] = ids else {
            return Ok(None);
        };
        run_now(manager.find(class, Value::Int(*id)))
    };
    let customer = only(CUSTOMER, &query.customers)?;
    let project = only(PROJECT, &query.projects)?;
    let today = DateTimeImmutable::now();
    let user = only(USER, &query.users)?;
    filename(&today, customer.as_ref(), project.as_ref(), user.as_ref())
}

/// The content of the file.
fn file(
    request: &RequestHandle,
    format: FileFormat,
    template: &Template,
    columns: Vec<Column>,
    records: &[Timesheet],
) -> Result<Vec<u8>, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let locale = template.locale.as_deref();
    let translate = |title: &str| {
        let text = translator.trans(Some(title.as_bytes()), &PhpArray::new(), None, locale)?;
        Ok(text.to_string_lossy().into_owned())
    };
    let table = Table::new(columns, records, translate).map_err(throwable)?;
    match format {
        FileFormat::Csv => Ok(csv::file(&table, template.separator)),
        FileFormat::Xlsx => xlsx::file(&table).map_err(throwable),
    }
}

/// `getFileResponse($file, $filename, $contentType)`: a file that the browser
/// stores.
///
/// # Errors
///
/// The file cannot be written.
pub fn attachment(content: Vec<u8>, name: &str, content_type: &str) -> Result<Response, Throwable> {
    let file = FileArgument::Temp(TempFile::new(content));
    let headers = [("Content-Type", content_type)];
    let mut response = binary_file_response::new(file, 200, headers, false, None, false, false)
        .map_err(throwable)?;
    response.set_auto_last_modified().map_err(throwable)?;
    response
        .set_content_disposition(DISPOSITION_ATTACHMENT.as_bytes(), name.as_bytes(), b"")
        .map_err(throwable)?;
    Ok(response)
}
