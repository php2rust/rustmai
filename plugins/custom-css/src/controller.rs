//! `Controller/CustomCssController.php`: the page to change the rules.

use std::sync::Arc;

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, flash, render, url};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::form::{CSS, CUSTOM_CSS_TYPE};
use crate::repository;

const CLASS: &str = "KimaiPlugin\\CustomCSSBundle\\Controller\\CustomCssController";
pub(crate) const ROUTE: &str = "custom_css";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "indexAction", vec![], index))
}

/// `indexAction($request, $repository)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "edit_custom_css")?;
    let data = &services.config().data_dir;
    let entity = StdClass::object(php_array![CSS => repository::read(data)]);
    let options = php_array!["action" => url(services, ROUTE, PhpArray::new())?];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(CUSTOM_CSS_TYPE, entity, options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        let css = form.get(CSS).and_then(|field| field.get_data());
        let css = css.map_err(throwable)?.to_php_string().unwrap_or_default();
        match repository::save(data, css.as_bytes()) {
            Ok(()) => flash(request, "success", UPDATE_SUCCESS)?,
            Err(error) => flash_error(request, &error.to_string(), UPDATE_ERROR)?,
        }
    }
    let rule_sets = if services.is_granted("select_custom_css")? {
        repository::predefined_styles()
    } else {
        PhpArray::new().into()
    };
    let view = form.create_view(None).map_err(throwable)?;
    let page = PageSetup::new("Custom CSS").with_help("plugin-custom-css.html");
    let parameters = php_array![
        "page_setup" => page.value(),
        "form" => view_object(&view),
        "rulesets" => rule_sets,
    ];
    render(services, request, "@CustomCSS/index.html.twig", parameters)
}
