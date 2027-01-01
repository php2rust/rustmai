//! `Controller/ShareController.php`: the pages for the client. Who knows the
//! address needs no account.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, render, render_view};
use kimai_rs::doctrine::entity::{read, read_text, related, text, write};
use kimai_rs::error::throwable;
use kimai_rs::pdf;
use kimai_rs::services::Services;
use kimai_rs::user::timezone_of;
use php2rs_compatibility_tools::date::{DateTimeImmutable, date_default_timezone_get};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;

use crate::entity::{customer_name, date, is_accessible, scope_name, set_date};
use crate::labels::{self, ENGLISH};
use crate::report::ReportData;
use crate::{branding, notifier, repository, visit};

const CLASS: &str = "KimaiPlugin\\ClientReportBundle\\Controller\\ShareController";
pub(crate) const ROUTE: &str = "client_report_share";
pub(crate) const PDF_ROUTE: &str = "client_report_share_pdf";
const NOT_FOUND: i64 = 404;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| {
        let token = Parameter::new("token").typed("string");
        action(services, CLASS, name, vec![token], body)
    };
    Class::new(CLASS)
        .with_method(method("show", show))
        .with_method(method("pdf", pdf))
}

/// The complete address of a page.
pub(crate) fn absolute_url(
    services: &Services,
    route: &str,
    parameters: PhpArray,
) -> Result<String, Throwable> {
    let kind = ReferenceType::AbsoluteUrl;
    let url = services.router.generate(route.as_bytes(), parameters, kind);
    Ok(url.map_err(throwable)?.to_string_lossy().into_owned())
}

/// The address for the client, or that of the PDF.
pub(crate) fn address_of(
    services: &Services,
    report: &Object,
    route: &str,
) -> Result<String, Throwable> {
    let token = read(report, "token").map_err(throwable)?;
    absolute_url(services, route, php_array!["token" => token])
}

/// `load($token)`.
fn load(services: &Services, arguments: &[Value]) -> Result<Option<Object>, Thrown> {
    let token = arguments.get(1).and_then(text).unwrap_or_default();
    match repository::find_by_token(&services.database, &token)? {
        Some(report) if is_accessible(&report)? => Ok(Some(report)),
        _ => Ok(None),
    }
}

/// `viewData($report)`. The client has no time zone, so the time of the page
/// is that of the person who made the link.
fn view_data(services: &Services, report: &Object) -> Result<PhpArray, Thrown> {
    let creator = related(report, "createdBy")?;
    let zone = creator.map(|creator| timezone_of(&creator)).transpose()?;
    let zone = zone.filter(|zone| !zone.is_empty());
    let zone = zone.unwrap_or_else(|| date_default_timezone_get().get_name());
    Ok(php_array![
        "data" => ReportData::new(&services.database, report)?.view(),
        "report" => Value::Object(report.clone()),
        "t" => labels::texts(&read_text(report, "locale")?),
        "branding" => branding::view(),
        "timezone" => zone,
    ])
}

/// `gone()`. An address that never existed gets the same answer.
fn gone(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let parameters = php_array![
        "t" => labels::texts(ENGLISH),
        "branding" => branding::view(),
    ];
    let page = "@ClientReport/public/gone.html.twig";
    let mut response = render(services, request, page, parameters)?;
    response
        .set_status_code(NOT_FOUND, None)
        .map_err(throwable)?;
    Ok(response)
}

/// `show($token)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let Some(report) = load(services, arguments).map_err(throwable)? else {
        return gone(services, request);
    };
    let user_agent = request.with(|request| request.headers().get("User-Agent", None));
    let user_agent = user_agent.map(|name| name.to_string_lossy().into_owned());
    let is_signed_in = services.user()?.is_some();
    if visit::counts(&user_agent.unwrap_or_default(), is_signed_in) {
        let is_first = register_view(services, &report).map_err(throwable)?;
        if is_first {
            let url = address_of(services, &report, ROUTE)?;
            notifier::notify(services, &report, &url).map_err(throwable)?;
        }
    }
    let data = view_data(services, &report).map_err(throwable)?;
    render(
        services,
        request,
        "@ClientReport/public/report.html.twig",
        data,
    )
}

/// `registerView()`. The result tells if it is the first one.
fn register_view(services: &Services, report: &Object) -> Result<bool, Thrown> {
    let views = to_int(&read(report, "views")?);
    write(report, "views", (views + 1).into())?;
    set_date(report, "lastViewAt", Some(DateTimeImmutable::now()))?;
    repository::save(&services.database, report)?;
    Ok(views == 0)
}

/// A PDF that the browser stores.
pub(crate) fn download(
    page: &[u8],
    options: &pdf::Options,
    name: &str,
) -> Result<Response, Throwable> {
    let file = pdf::convert(&String::from_utf8_lossy(page), options).map_err(throwable)?;
    let disposition = format!("attachment; filename=\"{name}\"");
    let headers = [
        ("Content-Type", "application/pdf"),
        ("Content-Disposition", &disposition),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}

/// The name of a file with only these characters.
pub(crate) fn file_name(name: &str) -> String {
    let is_known = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
    let mut result = String::new();
    let mut is_gap = false;
    for letter in name.chars() {
        if is_known(letter) {
            result.push(letter);
        } else if !is_gap {
            result.push('-');
        }
        is_gap = !is_known(letter);
    }
    format!("{}.pdf", result.trim_matches('-'))
}

/// `pdf($token)`.
fn pdf(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let Some(report) = load(services, arguments).map_err(throwable)? else {
        return gone(services, request);
    };
    let data = view_data(services, &report).map_err(throwable)?;
    let page = "@ClientReport/public/report.pdf.twig";
    let page = render_view(services, request, page, data)?;
    let name = || -> Result<String, Thrown> {
        let day = |property| -> Result<Option<String>, Thrown> {
            Ok(date(&report, property)?.map(|day| day.format("Y-m-d")))
        };
        let days = [day("dateStart")?, day("dateEnd")?].into_iter().flatten();
        let names = [customer_name(&report)?, scope_name(&report)?];
        // As PHP's `array_filter()`, which also removes the text "0".
        let parts = names.into_iter().chain(days);
        let parts: Vec<_> = parts
            .filter(|part| !part.is_empty() && part != "0")
            .collect();
        Ok(file_name(&parts.join("-")))
    };
    download(&page, &pdf::Options::default(), &name().map_err(throwable)?)
}
