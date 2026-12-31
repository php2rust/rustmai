//! The page with the list.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, has_token, redirect_to_route, render,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::event_log;

const CLASS: &str = "KimaiPlugin\\ExampleBundle\\Controller\\ExampleController";
pub(crate) const ROUTE: &str = "example_index";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "clear", vec![], clear))
}

fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_example")?;
    let limit = to_int(&services.configuration.find("example.limit"));
    let events = event_log::newest(&services.database, limit).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("example.title").with_actions("example").value(),
        "greeting" => services.configuration.find("example.greeting"),
        "events" => PhpArray::list(events.into_iter().map(Value::Array)),
    ];
    render(services, request, "@Example/index.html.twig", parameters)
}

fn clear(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "clear_example")?;
    if has_token(services, request, "example.clear")? {
        event_log::clear(&services.database).map_err(throwable)?;
        flash(request, "success", "action.delete.success")?;
    } else {
        flash(request, "error", "action.csrf.error")?;
    }
    redirect_to_route(services, request, ROUTE)
}
