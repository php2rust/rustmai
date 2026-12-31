//! The pages of `src/Controller/ExportController.php` for the formats that an
//! administrator makes, and `src/API/ExportController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::entity_pages::{flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent};
use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::api::no_content;
use crate::doctrine::entity::id_of;
use crate::doctrine::mapping::EXPORT_TEMPLATE;
use crate::error::throwable;
use crate::form::export_template::EXPORT_TEMPLATE_FORM;
use crate::services::Services;

const API_CLASS: &str = "App\\API\\ExportController";
const PERMISSION: &str = "create_export_template";

pub(super) fn api_class(services: &Arc<Services>) -> Class {
    let id = vec![Parameter::new("id").typed("int")];
    let delete = action(services, API_CLASS, "deleteTemplate", id, delete);
    Class::new(API_CLASS).with_method(delete)
}

/// `editExportForm($url, $request, $repository, $exportTemplate)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    template: &Object,
) -> Result<Response, Throwable> {
    let action = match id_of(template).map_err(throwable)? {
        Some(id) => {
            let parameters = php_array!["exportTemplate" => id];
            url(services, "export_template_edit", parameters)?
        }
        None => url(services, "export_template_create", PhpArray::new())?,
    };
    let options = php_array!["action" => action, "method" => "POST"];
    let value = Value::Object(template.clone());
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(EXPORT_TEMPLATE_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(template) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, "export");
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array!["form" => view_object(&view), "template" => value];
    render(services, request, "export/template.html.twig", parameters)
}

/// `createExportTemplate()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_export")?;
    deny_access_unless_granted(services, PERMISSION)?;
    let template = construct(EXPORT_TEMPLATE, &[]).map_err(throwable)?;
    save(services, request, &template)
}

/// `editExportTemplate($exportTemplate)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let template = find(services, EXPORT_TEMPLATE, id)?;
    deny_access_unless_granted(services, "create_export")?;
    deny_access_unless_granted(services, PERMISSION)?;
    save(services, request, &template)
}

/// `deleteTemplate($exportTemplate)`.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let template = find(services, EXPORT_TEMPLATE, id)?;
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, PERMISSION)?;
    services.database.remove(&template).map_err(throwable)?;
    no_content()
}
