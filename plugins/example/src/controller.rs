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
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::event_log;

const CLASS: &str = "KimaiPlugin\\ExampleBundle\\Controller\\ExampleController";
pub(crate) const BOX: &str = "KimaiPlugin\\ExampleBundle\\Controller\\ExampleController::box";
pub(crate) const YEAR_BOX: &str =
    "KimaiPlugin\\ExampleBundle\\Controller\\ExampleController::yearBox";
pub(crate) const ROUTE: &str = "example_index";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "clear", vec![], clear))
        .with_method(action(
            services,
            CLASS,
            "box",
            vec![
                Parameter::new("page").typed("int"),
                Parameter::new("customer").with_default(Value::Null),
                Parameter::new("project").with_default(Value::Null),
                Parameter::new("activity").with_default(Value::Null),
            ],
            details_box,
        ))
        .with_method(action(
            services,
            CLASS,
            "yearBox",
            vec![Parameter::new("year"), Parameter::new("boxConfiguration")],
            year_box,
        ))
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

/// A box in the page of a customer, a project or an activity.
fn details_box(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mut records = arguments.iter().skip(2);
    let record = records.find(|record| !record.is_null());
    let parameters = php_array![
        "record" => record.cloned().unwrap_or_default(),
        "page" => arguments.get(1).cloned().unwrap_or_default(),
    ];
    render(services, request, "@Example/box.html.twig", parameters)
}

/// A box in the page with the working times.
fn year_box(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let parameters = php_array![
        "year" => arguments.get(1).cloned().unwrap_or_default(),
        "boxConfiguration" => arguments.get(2).cloned().unwrap_or_default(),
    ];
    render(services, request, "@Example/year_box.html.twig", parameters)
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
