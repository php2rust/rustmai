//! `create()` and `edit()` of `src/Controller/CustomerController.php`: the
//! form for one customer.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::customer::PAGES;
use super::entity_pages::{entity_url, signed_in};
use super::form_page::{UPDATE_SUCCESS, empty_response, is_sent, show_save_error};
use super::{deny_access_unless_granted, flash, url};
use crate::doctrine::entity::id_of;
use crate::error::throwable;
use crate::form::customer::CUSTOMER_EDIT_FORM;
use crate::own_field;
use crate::services::Services;

/// `createAction()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_customer")?;
    let service = services.customer_service(request, &signed_in(services)?)?;
    let customer = service.create("").map_err(throwable)?;
    save(services, request, &customer)
}

/// `editAction($customer)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = PAGES.granted(services, arguments, "edit")?;
    own_field::load(&services.configuration, &customer).map_err(throwable)?;
    save(services, request, &customer)
}

/// `renderCustomerForm($customer, $request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    customer: &Object,
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let is_new = id_of(customer).map_err(throwable)?.is_none();
    let action = if is_new {
        url(services, "admin_customer_create", PhpArray::new())?
    } else {
        entity_url(services, "admin_customer_edit", customer)?
    };
    let value = Value::Object(customer.clone());
    let options = php_array![
        "action" => action,
        "method" => "POST",
        "include_budget" => services.is_granted_on("budget", &value)?,
        "include_time" => services.is_granted_on("time", &value)?,
    ];
    let form = services
        .form_factory(request, &user)?
        .create(CUSTOMER_EDIT_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.customer_service(request, &user)?.save(customer) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                if is_new {
                    return PAGES.redirect_after_create(services, customer);
                }
                if services.is_granted_on("view", &value)? {
                    return PAGES.redirect_to_details(services, customer);
                }
                return empty_response();
            }
            Err(error) => show_save_error(request, &error, &form)?,
        }
    }
    PAGES.show(services, request, "edit", customer, &form)
}
