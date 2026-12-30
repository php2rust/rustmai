//! `src/Controller/AboutController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::page_setup::PageSetup;
use super::{action, render};
use crate::services::Services;

const CLASS: &str = "App\\Controller\\AboutController";
const LICENSE: &str = include_str!("../../LICENSE");

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "license", Vec::new(), license))
}

/// `license()`: the versions, the credits and the licence.
fn license(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = php_array![
        "page_setup" => PageSetup::new("about.title").value(),
        "license" => LICENSE,
    ];
    render(services, request, "about/license.html.twig", parameters)
}
