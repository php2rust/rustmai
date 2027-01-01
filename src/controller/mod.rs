//! The controllers. Each one is a class whose methods use the services of the
//! request.

pub mod about;
mod access_token;
mod activity;
mod activity_details;
mod activity_form;
mod api_actions;
mod api_documentation;
mod api_entity;
mod api_entity_details;
mod api_entity_lists;
pub mod api_form;
mod api_invoice;
pub mod api_list;
mod api_status;
mod api_tag;
mod api_team;
pub mod api_timesheet;
mod api_user;
mod bookmark;
mod calendar;
mod contract;
mod customer;
mod customer_details;
mod customer_form;
mod dashboard;
pub mod data_table;
mod doctor;
pub mod entity_export;
pub mod entity_pages;
pub mod error;
mod export;
mod export_template;
mod favorite;
pub mod form_page;
mod help;
pub mod homepage;
mod invoice;
mod invoice_archive;
pub(crate) mod invoice_file;
mod invoice_template;
pub mod page_setup;
mod password_reset;
mod pdf_export;
mod permission;
mod plugin;
mod profile;
mod project;
mod project_details;
mod project_form;
mod quick_entry;
pub mod redirect;
mod registration;
pub mod reporting;
mod saml;
pub mod search;
pub mod security;
mod system_configuration;
mod tag;
mod team;
pub mod timesheet;
mod timesheet_batch;
pub(crate) mod timesheet_export;
mod timesheet_form;
mod two_factor;
mod user;
mod wizard;

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::{
    Controller, ControllerResult, Parameter, REQUEST_CLASS, as_request,
};
use symfony_http_kernel::controller_resolver::{ClassRegistry, Method};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::response_handle;
use symfony_routing::url_generator::ReferenceType;
use symfony_security_core::exception::Error as SecurityError;

pub use self::entity_pages::signed_in;
pub use self::invoice::has_token;
pub use self::invoice_file::send_file;
pub use self::timesheet_export::attachment;
pub use self::timesheet_form::find;
use crate::error::{message, throwable};
use crate::plugin::plugins;
use crate::services::Services;
use crate::theme::Theme;
use crate::twig::{Client, Page};
use crate::user::User;

/// The classes with all controllers that are ported.
///
/// # Errors
///
/// Two classes have the same name.
pub fn registry(services: &Arc<Services>) -> Result<Arc<ClassRegistry>, Throwable> {
    let mut registry = ClassRegistry::new();
    let classes = [
        about::class(services),
        api_actions::class(services),
        api_documentation::class(services),
        api_tag::class(services),
        api_team::class(services),
        activity::class(services),
        api_timesheet::class(services),
        api_user::class(services),
        bookmark::class(services),
        calendar::class(services),
        contract::class(services),
        customer::class(services),
        doctor::class(services),
        error::class(services),
        export::class(services),
        export_template::api_class(services),
        help::class(services),
        homepage::class(services),
        invoice::class(services),
        api_invoice::class(services),
        wizard::class(services),
        plugin::class(services),
        permission::class(services),
        profile::class(services),
        password_reset::class(services),
        project::class(services),
        quick_entry::class(services),
        system_configuration::class(services),
        redirect::framework_class(services),
        redirect::routing_class(services),
        registration::class(services),
        saml::class(services),
        security::class(services),
        security::two_factor_class(services),
        tag::class(services),
        team::class(services),
        timesheet::class(services),
        timesheet::team_class(services),
        user::class(services),
    ];
    let classes = classes
        .into_iter()
        .chain(api_entity::classes(services))
        .chain(api_status::classes(services))
        .chain(dashboard::classes(services))
        .chain(favorite::classes(services))
        .chain(reporting::classes(services))
        .chain(
            plugins()
                .iter()
                .flat_map(|plugin| plugin.controllers(services)),
        );
    for class in classes {
        registry.declare_class(class).map_err(throwable)?;
    }
    Ok(Arc::new(registry))
}

/// A function that is the code of a controller.
pub type Body = fn(&Arc<Services>, &RequestHandle, &[Value]) -> Result<Response, Throwable>;

/// A method of a controller: it gets the services, the request and all
/// arguments, of which the request is the first.
pub fn action(
    services: &Arc<Services>,
    class: &str,
    name: &str,
    parameters: Vec<Parameter>,
    body: impl Fn(&Arc<Services>, &RequestHandle, &[Value]) -> Result<Response, Throwable>
    + Send
    + Sync
    + 'static,
) -> Method {
    let services = Arc::clone(services);
    let parameters: Vec<_> = std::iter::once(Parameter::new("request").typed(REQUEST_CLASS))
        .chain(parameters)
        .collect();
    let controller = Controller::new(move |arguments: &[Value]| {
        let request = arguments
            .first()
            .and_then(as_request)
            .ok_or_else(|| message("the controller got no request"))?;
        let response = body(&services, &request, arguments)?;
        Ok(ControllerResult::Response(response_handle(response)))
    });
    Method::new(
        name,
        controller
            .with_name(format!("{class}::{name}"))
            .with_parameters(parameters),
    )
}

/// `createAccessDeniedException($message)`. A user whom only a remember-me
/// cookie signed in goes to the sign-in form, as with a refused permission.
pub fn access_denied(message: &str) -> Throwable {
    throwable(SecurityError::access_denied(message))
}

/// `denyAccessUnlessGranted($attribute)`, and the attribute `IsGranted`.
pub fn deny_access_unless_granted(services: &Services, attribute: &str) -> Result<(), Throwable> {
    deny_access_unless_granted_on(services, attribute, &Value::Null)
}

/// `denyAccessUnlessGranted($attribute, $subject)`.
pub fn deny_access_unless_granted_on(
    services: &Services,
    attribute: &str,
    subject: &Value,
) -> Result<(), Throwable> {
    if services.is_granted_on(attribute, subject)? {
        return Ok(());
    }
    let message = format!("Access Denied by #[IsGranted(\"{attribute}\")] on controller");
    Err(access_denied(&message))
}

/// `addFlash($type, $message)`: a message for the next page. The template
/// translates it.
pub fn flash(request: &RequestHandle, kind: &str, message: &str) -> Result<(), Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let Some(session) = session.as_flash_bag_aware() else {
        return Ok(());
    };
    let messages = session.get_flash_bag().map_err(throwable)?;
    messages.add(kind, Value::from(message)).map_err(throwable)
}

/// `generateUrl($route, $parameters)`.
pub fn url(services: &Services, route: &str, parameters: PhpArray) -> Result<Value, Throwable> {
    let router = &services.router;
    router
        .generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath)
        .map(Value::String)
        .map_err(throwable)
}

/// `redirectToRoute($route)` in the locale of the request.
pub fn redirect_to_route(
    services: &Services,
    request: &RequestHandle,
    route: &str,
) -> Result<Response, Throwable> {
    let locale = locale(request);
    let url = services
        .router
        .localized(route, &locale)
        .map_err(throwable)?;
    redirect_to(url, 302)
}

/// `new RedirectResponse($url, $status)`.
pub fn redirect_to(url: impl Into<PhpString>, status: i64) -> Result<Response, Throwable> {
    let headers = Vec::<(&str, &str)>::new();
    RedirectResponse::new(url, status, headers)
        .map(Response::from)
        .map_err(throwable)
}

/// `$request->getLocale()`.
pub fn locale(request: &RequestHandle) -> String {
    request
        .with(Request::get_locale)
        .to_string_lossy()
        .into_owned()
}

/// `isModalRequest()` and `isJavascriptRequest()` of `kimai_context`.
fn client(request: &RequestHandle) -> Client {
    request.with(|request| {
        let header = request.headers().get("X-Requested-With", None);
        let header = header.map(|header| header.to_string_lossy().to_ascii_lowercase());
        let header = header.unwrap_or_default();
        if request.is_xml_http_request() || header.contains("kimai-modal") {
            Client::Dialog
        } else if header.contains("kimai") {
            Client::Script
        } else {
            Client::Browser
        }
    })
}

/// The query of the main request.
pub(crate) fn main_query(services: &Services) -> PhpArray {
    let request = services.request_stack.get_main_request();
    let query = request.map(|request| request.with(|request| request.query().all().clone()));
    query.unwrap_or_default()
}

/// What the templates read of the request. A user has an own skin, and a
/// guest gets that of the system.
pub(crate) fn page(
    services: &Services,
    locale: String,
    route: Option<String>,
) -> Result<Page, Throwable> {
    let user = services.user()?;
    let configured = services.configuration.find("user.theme").to_php_string();
    let configured = configured.map(|skin| skin.to_string_lossy().into_owned());
    let skin = match user.as_ref().and_then(User::of) {
        Some(user) => user.skin(),
        None => configured.as_deref().unwrap_or("auto"),
    };
    Ok(Page {
        theme: Theme::new(&locale, skin),
        locale,
        format_locale: None,
        route,
        user,
        client: Client::Browser,
        is_embedded: false,
        query: main_query(services),
    })
}

/// `renderView($template, $parameters)`.
pub fn render_view(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    parameters: PhpArray,
) -> Result<Vec<u8>, Throwable> {
    let locales = Locales {
        texts: locale(request),
        formats: None,
    };
    render_with(services, request, locales, template, parameters)
}

/// The same with the texts in another language than that of the request.
pub fn render_view_in(
    services: &Services,
    request: &RequestHandle,
    language: &str,
    template: &str,
    parameters: PhpArray,
) -> Result<Vec<u8>, Throwable> {
    let locales = Locales {
        texts: language.to_owned(),
        formats: None,
    };
    render_with(services, request, locales, template, parameters)
}

/// The language of a document that is not that of the request.
struct Locales {
    texts: String,
    /// The locale of dates and numbers, if it is not that of the user.
    formats: Option<String>,
}

/// The page with these locales.
fn render_with(
    services: &Services,
    request: &RequestHandle,
    locales: Locales,
    template: &str,
    parameters: PhpArray,
) -> Result<Vec<u8>, Throwable> {
    let route = request.with(|request| request.attributes().get("_route", Value::Null));
    let route = route.to_php_string();
    let route = route.map(|route| route.to_string_lossy().into_owned());
    let mut page = page(services, locales.texts, route)?;
    page.format_locale = locales.formats;
    page.client = client(request);
    page.is_embedded = services.request_stack.get_parent_request().is_some();
    let renderer = &services.renderer;
    renderer
        .render(template, parameters, page)
        .map_err(throwable)
}

/// `render($template, $parameters)`.
pub fn render(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    parameters: PhpArray,
) -> Result<Response, Throwable> {
    let page = render_view(services, request, template, parameters)?;
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(Some(page), 200, headers).map_err(throwable)
}

/// `$request->query->getInt($name)` of Symfony 6.4, which Kimai uses: a text
/// that is not a number is 0. Symfony 8 refuses it.
pub fn number_of(bag: &InputBag, name: &str) -> Result<i64, Throwable> {
    // It refuses a list, as Symfony 6.4 does.
    bag.get(name, Value::Null).map_err(throwable)?;
    Ok(bag.get_int(name, 0).unwrap_or_default())
}

/// `$request->request->getBoolean($name)` of Symfony 6.4: a text that is not a
/// boolean is `false`. Symfony 8 refuses it.
pub fn is_on(bag: &InputBag, name: &str) -> bool {
    bag.get_boolean(name, false).unwrap_or_default()
}
