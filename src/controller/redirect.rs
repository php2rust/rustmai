//! The two redirect controllers of Symfony: one for the routes of
//! `config/routes.yaml` that only redirect, and one for a path with a wrong
//! final slash.

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::controller::redirect_controller::{IgnoreAttributes, RedirectController};

use super::action;
use crate::error::throwable;
use crate::routing::RouterObject;
use crate::services::Services;

const FRAMEWORK: &str = "Symfony\\Bundle\\FrameworkBundle\\Controller\\RedirectController";
const ROUTING: &str = "Symfony\\Component\\Routing\\Controller\\RedirectController";

pub(super) fn framework_class(services: &Arc<Services>) -> Class {
    let parameters = vec![
        Parameter::new("route").typed("string"),
        Parameter::new("permanent").with_default(Value::Bool(false)),
        Parameter::new("ignoreAttributes").with_default(Value::Bool(false)),
        Parameter::new("keepRequestMethod").with_default(Value::Bool(false)),
        Parameter::new("keepQueryParams").with_default(Value::Bool(false)),
    ];
    Class::new(FRAMEWORK).with_method(action(
        services,
        FRAMEWORK,
        "redirectAction",
        parameters,
        to_route,
    ))
}

pub(super) fn routing_class(services: &Arc<Services>) -> Class {
    let parameters = vec![
        Parameter::new("path").typed("string"),
        Parameter::new("permanent").with_default(Value::Bool(false)),
        Parameter::new("scheme").with_default(Value::Null),
    ];
    Class::new(ROUTING).with_method(action(
        services,
        ROUTING,
        "urlRedirectAction",
        parameters,
        to_url,
    ))
}

fn text(value: Option<&Value>) -> Option<String> {
    let text = value.filter(|value| !value.is_null())?.to_php_string()?;
    Some(text.to_string_lossy().into_owned())
}

fn to_route(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let flag = |index: usize| arguments.get(index).is_some_and(Value::is_truthy);
    let router = Value::new_object(RouterObject(Arc::clone(&services.router)));
    RedirectController::new(Some(router), None, None)
        .redirect_action(
            request,
            &text(arguments.get(1)).unwrap_or_default(),
            flag(2),
            &IgnoreAttributes::of(arguments.get(3)),
            flag(4),
            flag(5),
        )
        .map(Response::from)
        .map_err(throwable)
}

fn to_url(
    _: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    RedirectController::default()
        .url_redirect_action(
            request,
            &text(arguments.get(1)).unwrap_or_default(),
            arguments.get(2).is_some_and(Value::is_truthy),
            text(arguments.get(3)).as_deref(),
            None,
            None,
            false,
        )
        .map(Response::from)
        .map_err(throwable)
}
