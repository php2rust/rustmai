//! `Controller/`.

mod absence;
mod absence_form;
mod calendar;
mod contract;
mod decision;
mod feed;
mod public_holiday;

use std::sync::Arc;

pub(crate) use absence_form::find as find_absence;
pub(crate) use decision::TOKEN as DECISION_TOKEN;
use kimai_rs::controller::{Body, action};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
pub(crate) use public_holiday::TOKEN as HOLIDAY_TOKEN;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::{Class, Method};

use crate::model::current_year;

/// The pages of the plugin.
pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    vec![
        absence::class(services),
        calendar::class(services),
        contract::class(services),
        feed::class(services),
        public_holiday::class(services),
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

/// The year of the address, or this year.
fn year(arguments: &[Value]) -> i64 {
    number(arguments, 1).unwrap_or_else(current_year)
}
