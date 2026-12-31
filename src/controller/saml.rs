//! `src/Controller/Auth/SamlController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;
use symfony_security_http::security_request_attributes::SecurityRequestAttributes;
use symfony_security_http::util::target_path_trait::get_target_path;

use super::action;
use crate::doctrine::entity::text;
use crate::error::{message, throwable};
use crate::saml::Saml;
use crate::security::FIREWALL;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\Auth\\SamlController";
/// The bytes that the protocol permits for `RelayState`.
const MAX_STATE: usize = 80;

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "loginAction", vec![], login))
        .with_method(action(services, CLASS, "metadataAction", vec![], metadata))
        .with_method(action(
            services,
            CLASS,
            "assertionConsumerServiceAction",
            vec![],
            |services, _, _| {
                // The authenticator answers the requests with a message.
                check_active(services)?;
                Err(message(
                    "You must configure the check path in your firewall.",
                ))
            },
        ))
        .with_method(action(
            services,
            CLASS,
            "logoutAction",
            vec![],
            |services, _, _| {
                check_active(services)?;
                Err(message(
                    "You must configure the logout path in your firewall.",
                ))
            },
        ))
}

fn check_active(services: &Services) -> Result<(), Throwable> {
    if services.configuration.is_saml_active() {
        return Ok(());
    }
    let error = HttpException::not_found(HttpArgs::message("SAML deactivated"));
    Err(throwable(error))
}

/// `loginAction()`: sends the browser to the identity provider.
fn login(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    const ERROR: &str = SecurityRequestAttributes::AUTHENTICATION_ERROR;
    check_active(services)?;
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let mut error = request.with(|request| request.attributes().get(ERROR, Value::Null));
    if error.is_null() {
        error = session.remove(ERROR).map_err(throwable)?;
    }
    if !error.is_null() {
        // A new request could fail in the same way, without an end.
        let text = match error
            .as_object()
            .map(|error| error.call_method("getMessage", &[]))
        {
            Some(Some(Ok(text))) => text,
            _ => error,
        };
        let text = text.to_php_string().unwrap_or_default();
        return Err(message(text.to_string_lossy().into_owned()));
    }

    let target = get_target_path(&*session, FIREWALL).map_err(throwable)?;
    let target = target.as_ref().and_then(text);
    let mut target = match target.filter(|target| !target.is_empty()) {
        Some(target) => target,
        None => services
            .router
            .generate(b"homepage", PhpArray::new(), ReferenceType::AbsoluteUrl)
            .map_err(throwable)?
            .to_string_lossy()
            .into_owned(),
    };
    let cuts = services
        .configuration
        .find("saml.connection.cleanupLongRelayState");
    if cuts.is_truthy()
        && target.len() > MAX_STATE
        && let Some(end) = target.find('?')
    {
        target.truncate(end);
    }
    let url = Saml::new(services)?.login(&target)?;
    let response = RedirectResponse::new(url, 302, Vec::<(&str, &str)>::new());
    response.map(Response::from).map_err(throwable)
}

/// `metadataAction()`.
fn metadata(
    services: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_active(services)?;
    let metadata = Saml::new(services)?.metadata()?;
    let headers = ResponseHeaderBag::new([("Content-Type", "xml")]).map_err(throwable)?;
    Response::new(Some(metadata), 200, headers).map_err(throwable)
}
