//! `Controller/OidcController.php`.

use std::sync::Arc;

use kimai_rs::controller::{action, render};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;

use crate::client::{Stop, begin};
use crate::settings::is_enabled;

const CLASS: &str = "KimaiPlugin\\OidcBundle\\Controller\\OidcController";
pub(crate) const START: &str = "kimai_oidc_start";
pub(crate) const FAILED: &str = "kimai_oidc_failed";
pub(crate) const SCRIPT: &str = "kimai_oidc_script";
/// No other server gets an address with a code or a state.
const PRIVATE: [(&str, &str); 2] = [
    ("Cache-Control", "no-store"),
    ("Referrer-Policy", "no-referrer"),
];
const SEE_OTHER: i64 = 303;
const OK: i64 = 200;
const UNAUTHORIZED: i64 = 401;

/// What a route does.
type Page = fn(&Arc<Services>, &RequestHandle) -> Result<Response, Throwable>;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let pages: [(_, Page); 4] = [
        ("start", start),
        ("callback", |_, _| Err(not_found())),
        ("failed", failed),
        ("script", |_, _| script()),
    ];
    let mut class = Class::new(CLASS);
    for (name, page) in pages {
        let run = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
            if is_enabled() {
                page(services, request)
            } else {
                Err(not_found())
            }
        };
        class = class.with_method(action(services, CLASS, name, vec![], run));
    }
    class
}

fn not_found() -> Throwable {
    throwable(HttpException::not_found(HttpArgs::default()))
}

/// The path of a route without a language.
pub(crate) fn path(services: &Services, route: &str) -> Result<PhpString, Throwable> {
    let (route, reference) = (route.as_bytes(), ReferenceType::AbsolutePath);
    let path = services.router.generate(route, PhpArray::new(), reference);
    path.map_err(throwable)
}

/// The answer that sends the browser to an address and that nobody stores.
pub(crate) fn redirect(address: impl Into<PhpString>) -> Result<Response, Throwable> {
    let answer = RedirectResponse::new(address, SEE_OTHER, PRIVATE.to_vec());
    answer.map(Response::from).map_err(throwable)
}

/// `start($request)`.
fn start(services: &Arc<Services>, request: &RequestHandle) -> Result<Response, Throwable> {
    match begin(request) {
        Ok(address) => redirect(address),
        Err(Stop::Error(error)) => Err(error),
        Err(Stop::Failure(reason)) => {
            tracing::warn!("Kimai OIDC start failed. {reason}");
            redirect(path(services, FAILED)?)
        }
    }
}

/// `failed()`.
fn failed(services: &Arc<Services>, request: &RequestHandle) -> Result<Response, Throwable> {
    let mut page = render(services, request, "@Oidc/failed.html.twig", PhpArray::new())?;
    page.set_status_code(UNAUTHORIZED, None)
        .map_err(throwable)?;
    for (name, value) in PRIVATE {
        let headers = page.headers_mut();
        headers
            .set(name.as_bytes(), value, true)
            .map_err(throwable)?;
    }
    Ok(page)
}

/// `script()`.
fn script() -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new(vec![
        ("Content-Type", "text/javascript; charset=UTF-8"),
        ("X-Content-Type-Options", "nosniff"),
        ("Cache-Control", "no-cache"),
    ]);
    let script = include_str!("login.js");
    Response::new(Some(script), OK, headers.map_err(throwable)?).map_err(throwable)
}
