//! `export()` of `src/Controller/TimesheetAbstractController.php`, and
//! `src/Export/Base/HtmlRenderer.php`: a file or a page with the time records
//! that the search finds.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::binary_file_response::{self, FileArgument, TempFile};
use symfony_http_foundation::header_utils::DISPOSITION_ATTACHMENT;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::user::UserRef;
use symfony_security_core::user::user_interface::user_value;
use symfony_translation_contracts::TranslatorInterface as _;

use super::search::handle_search;
use super::timesheet::{ROUTE, SEARCH_NAME, toolbar_form};
use super::{deny_access_unless_granted, locale, redirect_to_route, render};
use crate::doctrine::mapping::{CUSTOMER, PROJECT};
use crate::error::{message, throwable};
use crate::export::columns::columns;
use crate::export::filename::filename;
use crate::export::{FileFormat, Kind, Table, Template, csv, timesheet_exporter, xlsx};
use crate::form::toolbar::timesheet as toolbar;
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
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "export_own_timesheet")?;
    let account = services.user()?;
    let account = account.ok_or_else(|| message("the export needs a user"))?;
    let user = User::of(&account).ok_or_else(|| message("the export needs a user"))?;

    let exporter = arguments.get(1).and_then(Value::to_php_string);
    let exporter = exporter.unwrap_or_default().to_string_lossy().into_owned();
    let exporter = timesheet_exporter(&services.database, &exporter).map_err(throwable)?;
    let exporter = exporter.ok_or_else(|| refuse(404, "Not Found"))?;

    let mut query = TimesheetQuery::new(None);
    query.base.order = Order::Ascending;
    let factory = services.form_factory(request, user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    // The search of the page counts, also when it is empty, and not the
    // default search of the user.
    request
        .with_mut(|request| request.query_mut().set("performSearch", Value::Bool(true)))
        .map_err(throwable)?;
    if handle_search(services, request, user, &form, SEARCH_NAME)?.is_none() {
        return redirect_to_route(services, request, ROUTE);
    }
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }
    query.users = vec![user.id()];

    let records = timesheet::find_all(&services.database, &query).map_err(throwable)?;
    match exporter.kind {
        Kind::Pdf => Err(refuse(501, "PDF files are not ported yet.")),
        Kind::Print => print(services, request, &account, &query, records),
        Kind::Spreadsheet(format, template) => {
            let records: Vec<_> = records.into_iter().map(Timesheet::from_object).collect();
            let name = file_name(services, &query).map_err(throwable)?;
            let content = file(services, request, format, &template, &records)?;
            attachment(content, &format!("{name}.{}", format.extension()), format)
        }
    }
}

/// `HtmlRenderer`: the page that the browser prints.
fn print(
    services: &Services,
    request: &RequestHandle,
    account: &UserRef,
    query: &TimesheetQuery,
    records: Vec<Object>,
) -> Result<Response, Throwable> {
    let date =
        |date: &Option<DateTimeImmutable>| date.clone().map_or(Value::Null, DateTime::object);
    let query = view_object(
        "App\\Repository\\Query\\TimesheetQuery",
        [
            ("getUser", user_value(account)),
            ("getBegin", date(&query.begin)),
            ("getEnd", date(&query.end)),
        ],
    );
    let parameters = php_array![
        "query" => query,
        "entries" => PhpArray::list(records.into_iter().map(Value::Object)),
        "timesheetMetaFields" => PhpArray::new(),
    ];
    render(services, request, "timesheet/export.html.twig", parameters)
}

/// The name of the file. It has the name of the customer or of the project if
/// the user selected only one.
fn file_name(services: &Services, query: &TimesheetQuery) -> Result<String, Thrown> {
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
    filename(&today, customer.as_ref(), project.as_ref())
}

/// The content of the file.
fn file(
    services: &Services,
    request: &RequestHandle,
    format: FileFormat,
    template: &Template,
    records: &[Timesheet],
) -> Result<Vec<u8>, Throwable> {
    let shows_rates = services.is_granted("view_rate_own_timesheet")?;
    let columns = columns(&template.columns, shows_rates);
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
pub(super) fn attachment(
    content: Vec<u8>,
    name: &str,
    format: FileFormat,
) -> Result<Response, Throwable> {
    let file = FileArgument::Temp(TempFile::new(content));
    let headers = [("Content-Type", format.content_type())];
    let mut response = binary_file_response::new(file, 200, headers, false, None, false, false)
        .map_err(throwable)?;
    response.set_auto_last_modified().map_err(throwable)?;
    response
        .set_content_disposition(DISPOSITION_ATTACHMENT.as_bytes(), name.as_bytes(), b"")
        .map_err(throwable)?;
    Ok(response)
}
