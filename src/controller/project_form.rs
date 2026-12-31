//! `createAction()`, `createWithCustomerAction()` and `editAction()` of
//! `src/Controller/ProjectController.php`: the form for one project.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::entity_pages::{entity_url, flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, empty_response, is_sent, show_save_error};
use super::project::PAGES;
use super::timesheet_form::find;
use super::{deny_access_unless_granted, deny_access_unless_granted_on, flash, url};
use crate::doctrine::entity::id_of;
use crate::doctrine::mapping::CUSTOMER;
use crate::error::throwable;
use crate::form::project::PROJECT_EDIT_FORM;
use crate::own_field;
use crate::services::Services;

/// `createEditForm($project, $currency)`.
fn edit_form(
    services: &Services,
    request: &RequestHandle,
    project: &Object,
) -> Result<FormRef, Throwable> {
    let action = if id_of(project).map_err(throwable)?.is_none() {
        url(services, "admin_project_create", PhpArray::new())?
    } else {
        entity_url(services, "admin_project_edit", project)?
    };
    let value = Value::Object(project.clone());
    let options = php_array![
        "action" => action,
        "method" => "POST",
        "include_budget" => services.is_granted_on("budget", &value)?,
        "include_time" => services.is_granted_on("time", &value)?,
    ];
    services
        .form_factory(request, &signed_in(services)?)?
        .create(PROJECT_EDIT_FORM, value, options)
        .map_err(throwable)
}

/// `createAction()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_project")?;
    create_project(services, request, None)
}

/// `createWithCustomerAction($customer)`.
pub(super) fn create_with_customer(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = find(services, CUSTOMER, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "create_project")?;
    deny_access_unless_granted_on(services, "edit", &Value::Object(customer.clone()))?;
    create_project(services, request, Some(&customer))
}

/// `createProject($customer)`.
fn create_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    customer: Option<&Object>,
) -> Result<Response, Throwable> {
    let service = services.project_service(request, &signed_in(services)?)?;
    let project = service.create(customer).map_err(throwable)?;
    let form = edit_form(services, request, &project)?;
    if is_sent(request, &form)? {
        match service.save(&project) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return PAGES.redirect_after_create(services, &project);
            }
            Err(error) => show_save_error(request, &error, &form)?,
        }
    }
    PAGES.show(services, request, "edit", &project, &form)
}

/// `editAction($project)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = PAGES.granted(services, arguments, "edit")?;
    own_field::load(&services.configuration, &project).map_err(throwable)?;
    let form = edit_form(services, request, &project)?;
    if is_sent(request, &form)? {
        let service = services.project_service(request, &signed_in(services)?)?;
        match service.save(&project) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                if services.is_granted_on("view", &Value::Object(project.clone()))? {
                    return PAGES.redirect_to_details(services, &project);
                }
                return empty_response();
            }
            Err(error) => flash_thrown(request, &error.into_thrown(), UPDATE_ERROR)?,
        }
    }
    PAGES.show(services, request, "edit", &project, &form)
}
