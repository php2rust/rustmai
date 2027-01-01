//! `Controller/`.

mod engagement;
mod mail;
mod overview;
mod ruleset;
mod signature;
mod week;

use std::sync::Arc;

use kimai_rs::controller::{Body, action};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::{Class, Method};

/// The pages of the plugin.
pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    vec![
        engagement::class(services),
        mail::class(services),
        overview::class(services),
        ruleset::class(services),
        signature::class(services),
        week::class(services),
    ]
}

/// A method whose parameters are numbers.
fn numbers(
    services: &Arc<Services>,
    class: &'static str,
    name: &'static str,
    parameters: &[&str],
    body: Body,
) -> Method {
    let parameters = parameters.iter();
    let parameters = parameters.map(|name| Parameter::new(*name).typed("int").nullable());
    action(services, class, name, parameters.collect(), body)
}

/// A number of the address.
fn number(arguments: &[Value], position: usize) -> Option<i64> {
    let value = arguments.get(position).filter(|value| !value.is_null());
    value.map(to_int)
}

/// The id of the address.
fn id(arguments: &[Value]) -> i64 {
    number(arguments, 1).unwrap_or_default()
}

/// The year and the week, or the year and the month of the address.
fn period(arguments: &[Value]) -> [i64; 2] {
    [2, 3].map(|position| number(arguments, position).unwrap_or_default())
}
