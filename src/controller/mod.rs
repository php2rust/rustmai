//! The controllers. Each one is a class whose methods use the services of the
//! request.

pub mod error;
pub mod homepage;
pub mod redirect;
pub mod security;

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::{
    Controller, ControllerResult, Parameter, REQUEST_CLASS, as_request,
};
use symfony_http_kernel::controller_resolver::{ClassRegistry, Method};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::response_handle;

use crate::error::{message, throwable};
use crate::services::Services;
use crate::theme::Theme;

/// The classes with all controllers that are ported.
///
/// # Errors
///
/// Two classes have the same name.
pub fn registry(services: &Arc<Services>) -> Result<Arc<ClassRegistry>, Throwable> {
    let mut registry = ClassRegistry::new();
    for class in [
        error::class(services),
        homepage::class(services),
        redirect::framework_class(services),
        redirect::routing_class(services),
        security::class(services),
    ] {
        registry.declare_class(class).map_err(throwable)?;
    }
    Ok(Arc::new(registry))
}

/// The code of a controller: it gets the services, the request and all
/// arguments.
type Body = fn(&Arc<Services>, &RequestHandle, &[Value]) -> Result<Response, Throwable>;

/// A method of a controller: it gets the services, the request and all
/// arguments, of which the request is the first.
fn action(
    services: &Arc<Services>,
    class: &str,
    name: &str,
    parameters: Vec<Parameter>,
    body: Body,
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

/// `redirectToRoute($route)` in the locale of the request.
fn redirect_to_route(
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
pub(crate) fn redirect_to(url: impl Into<PhpString>, status: i64) -> Result<Response, Throwable> {
    let headers = Vec::<(&str, &str)>::new();
    RedirectResponse::new(url, status, headers)
        .map(Response::from)
        .map_err(throwable)
}

/// `$request->getLocale()`.
pub(crate) fn locale(request: &RequestHandle) -> String {
    request
        .with(symfony_http_foundation::request::Request::get_locale)
        .to_string_lossy()
        .into_owned()
}

/// The theme for the user of the request, or the system's skin without one.
pub(crate) fn theme(services: &Services, locale: &str) -> Result<Theme, Throwable> {
    let user = services.current_user()?;
    let configured = services.configuration.find("user.theme").to_php_string();
    let configured = configured.map(|skin| skin.to_string_lossy().into_owned());
    let skin = match &user {
        Some(user) => user.skin(),
        None => configured.as_deref().unwrap_or("auto"),
    };
    Ok(Theme::new(locale, skin))
}

/// `render($template, $parameters)`.
fn render(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    parameters: PhpArray,
) -> Result<Response, Throwable> {
    let locale = locale(request);
    let theme = theme(services, &locale)?;
    let page = services
        .renderer
        .render(template, parameters, &locale, theme)
        .map_err(throwable)?;
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(Some(page), 200, headers).map_err(throwable)
}
