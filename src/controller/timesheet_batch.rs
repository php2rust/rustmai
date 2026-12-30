//! `multiUpdate()` and `multiDelete()` of
//! `src/Controller/TimesheetAbstractController.php`: the actions for the
//! records that the user selected in the list.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::page_setup::PageSetup;
use super::timesheet::{ROUTE, batch_form, url};
use super::timesheet_form::FormPage;
use super::{deny_access_unless_granted, flash, redirect_to_route, render};
use crate::error::throwable;
use crate::form::multi_update::{self, TIMESHEET_MULTI_UPDATE};
use crate::services::Services;
use crate::timesheet::multi_update::MultiUpdate;
use crate::timesheet::record::Timesheet;

/// The data of a form.
fn data_of(form: &FormRef) -> Result<PhpArray, Throwable> {
    let data = form.get_data().map_err(throwable)?;
    Ok(multi_update::values(&data))
}

/// `getEntities()`.
fn entities(data: &PhpArray) -> Value {
    let entities = data.get(&Key::from("entities")).cloned();
    entities.unwrap_or_else(|| PhpArray::new().into())
}

/// The records of a list.
fn records(entities: &Value) -> Vec<Timesheet> {
    match entities {
        Value::Array(entities) => entities.values().filter_map(Timesheet::of).collect(),
        _ => Vec::new(),
    }
}

/// `getMultiUpdateForm($dto)`.
fn update_form(page: &FormPage<'_>, selected: Value) -> Result<FormRef, Throwable> {
    let services = page.services;
    let options = php_array![
        "action" => url(services, "timesheet_multi_update", PhpArray::new())?,
        "method" => "POST",
        "include_exported" => services.is_granted("edit_export_own_timesheet")?,
        "include_billable" => services.is_granted("edit_billable_own_timesheet")?,
        "include_rate" => services.is_granted("edit_rate_own_timesheet")?,
    ];
    let data = multi_update::timesheet_data(selected);
    let form = page.factory.create(TIMESHEET_MULTI_UPDATE, data, options);
    form.map_err(throwable)
}

/// `multiUpdateAction()`. The list sends only the ids; then the page sends
/// them again with the changes.
pub(super) fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "edit_own_timesheet")?;
    let page = FormPage::new(services, request)?;
    let list = batch_form(services, &*page.factory)?;
    let selected = if page.is_sent(&list)? {
        entities(&data_of(&list)?)
    } else {
        PhpArray::new().into()
    };
    let form = update_form(&page, selected)?;
    let is_sent = page.is_sent(&form)?;

    let data = data_of(&form)?;
    let selected = entities(&data);
    let records = records(&selected);
    // One record without the permission stops the change of all.
    for record in &records {
        if !services.is_granted_on("edit", &record.value())? {
            let id = record.id().map_err(throwable)?.unwrap_or_default();
            let message = format!("Not allowed to edit timesheet {id}");
            return Err(throwable(SecurityError::access_denied(message)));
        }
    }
    if records.is_empty() {
        return redirect_to_route(services, request, ROUTE);
    }

    if is_sent {
        let changes = MultiUpdate::of(&data).map_err(throwable)?;
        if changes.is_empty() {
            let message = format!("No changes for {} entries detected.", records.len());
            flash(request, "success", &message)?;
            return redirect_to_route(services, request, ROUTE);
        }
        for record in &records {
            changes.apply(record).map_err(throwable)?;
        }
        match page.service.update_all(&records) {
            Ok(()) => return page.leave(),
            Err(error) => page.show_error(&error, &form)?,
        }
    }

    let view = form.create_view(None).map_err(throwable)?;
    let setup = PageSetup::new("timesheet.title").with_help("timesheet.html");
    let parameters = php_array![
        "page_setup" => setup.value(),
        "form" => view_object(&view),
        "dto" => php_array!["entities" => selected],
        "back" => ROUTE,
    ];
    let template = "timesheet/multi-update.html.twig";
    render(services, request, template, parameters)
}

/// `multiDeleteAction()`. A record that the user cannot delete stays.
pub(super) fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "delete_own_timesheet")?;
    let page = FormPage::new(services, request)?;
    let form = batch_form(services, &*page.factory)?;
    if page.is_sent(&form)? {
        let mut selected = Vec::new();
        for record in records(&entities(&data_of(&form)?)) {
            if services.is_granted_on("delete", &record.value())? {
                selected.push(record);
            }
        }
        match page.service.delete_all(&selected) {
            Ok(()) => flash(request, "success", "action.delete.success")?,
            Err(error) => page.flash_error(&error.into(), "action.delete.error")?,
        }
    }
    redirect_to_route(services, request, ROUTE)
}
