//! `createAction()`, `createWithProjectAction()` and `editAction()` of
//! `src/Controller/ActivityController.php`: the form for one activity.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::activity::PAGES;
use super::entity_pages::{entity_url, flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, empty_response, is_sent, show_save_error};
use super::timesheet_form::find;
use super::{deny_access_unless_granted, deny_access_unless_granted_on, flash, url};
use crate::doctrine::entity::{id, id_of, related};
use crate::doctrine::mapping::PROJECT;
use crate::error::throwable;
use crate::form::activity::ACTIVITY_EDIT_FORM;
use crate::own_field;
use crate::services::Services;

/// The address that gets the form.
fn form_url(services: &Services, activity: &Object) -> Result<Value, Throwable> {
    if id_of(activity).map_err(throwable)?.is_some() {
        return entity_url(services, "admin_activity_edit", activity);
    }
    match related(activity, "project").map_err(throwable)? {
        Some(project) => {
            let project = php_array!["project" => id(&project).map_err(throwable)?];
            url(services, "admin_activity_create_with_project", project)
        }
        None => url(services, "admin_activity_create", PhpArray::new()),
    }
}

/// `createEditForm($activity)`.
fn edit_form(
    services: &Services,
    request: &RequestHandle,
    activity: &Object,
) -> Result<FormRef, Throwable> {
    let value = Value::Object(activity.clone());
    let options = php_array![
        "action" => form_url(services, activity)?,
        "method" => "POST",
        "include_budget" => services.is_granted_on("budget", &value)?,
        "include_time" => services.is_granted_on("time", &value)?,
    ];
    services
        .form_factory(request, &signed_in(services)?)?
        .create(ACTIVITY_EDIT_FORM, value, options)
        .map_err(throwable)
}

/// `createAction()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_activity")?;
    create_activity(services, request, None)
}

/// `createWithProjectAction($project)`.
pub(super) fn create_with_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = find(services, PROJECT, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "create_activity")?;
    deny_access_unless_granted_on(services, "view", &Value::Object(project.clone()))?;
    create_activity(services, request, Some(&project))
}

/// `createActivity($project)`.
fn create_activity(
    services: &Arc<Services>,
    request: &RequestHandle,
    project: Option<&Object>,
) -> Result<Response, Throwable> {
    let service = services.activity_service(request, &signed_in(services)?)?;
    let activity = service.create(project).map_err(throwable)?;
    let form = edit_form(services, request, &activity)?;
    if is_sent(request, &form)? {
        match service.save(&activity) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return PAGES.redirect_after_create(services, &activity);
            }
            Err(error) => show_save_error(request, &error, &form)?,
        }
    }
    PAGES.show(services, request, "edit", &activity, &form)
}

/// `editAction($activity)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = PAGES.granted(services, arguments, "edit")?;
    own_field::load(&services.configuration, &activity).map_err(throwable)?;
    let form = edit_form(services, request, &activity)?;
    if is_sent(request, &form)? {
        let service = services.activity_service(request, &signed_in(services)?)?;
        match service.save(&activity) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                if services.is_granted_on("view", &Value::Object(activity.clone()))? {
                    return PAGES.redirect_to_details(services, &activity);
                }
                return empty_response();
            }
            Err(error) => flash_thrown(request, &error.into_thrown(), UPDATE_ERROR)?,
        }
    }
    PAGES.show(services, request, "edit", &activity, &form)
}
