//! `multiUpdate()` and `multiDelete()` of
//! `src/Controller/TimesheetAbstractController.php`: the actions for the
//! records that the user selected in the list.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::timesheet::{Records, batch_form};
use super::timesheet_form::FormPage;
use super::{deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::doctrine::entity::items;
use crate::doctrine::mapping::TIMESHEET;
use crate::error::throwable;
use crate::form::multi_update::{self, TIMESHEET_MULTI_UPDATE};
use crate::own_field;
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
    let (services, records) = (page.services, page.records);
    let is_granted = |action| services.is_granted(&records.permission(action));
    let options = php_array![
        "action" => url(services, &records.route_of("multi_update"), PhpArray::new())?,
        "method" => "POST",
        "include_exported" => is_granted("edit_export")?,
        "include_billable" => is_granted("edit_billable")?,
        "include_rate" => is_granted("edit_rate")?,
        "include_user" => records.is_team(),
    ];
    // A new record has only the own fields that a plugin defines now.
    let new = construct(TIMESHEET, &[]).map_err(throwable)?;
    own_field::load(&services.configuration, &new).map_err(throwable)?;
    let fields = items(&new, "meta").map_err(throwable)?;
    let data = multi_update::timesheet_data(selected, &fields).map_err(throwable)?;
    let form = page.factory.create(TIMESHEET_MULTI_UPDATE, data, options);
    form.map_err(throwable)
}

/// `multiUpdateAction()`. The list sends only the ids; then the page sends
/// them again with the changes.
pub(super) fn update(
    kind: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, &kind.permission("edit"))?;
    let page = FormPage::new(kind, services, request)?;
    let list = batch_form(kind, services, &*page.factory)?;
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
        return redirect_to_route(services, request, kind.route);
    }

    if is_sent {
        let changes = MultiUpdate::of(&data).map_err(throwable)?;
        if changes.is_empty() {
            let message = format!("No changes for {} entries detected.", records.len());
            flash(request, "success", &message)?;
            return redirect_to_route(services, request, kind.route);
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
    let parameters = php_array![
        "page_setup" => kind.page_setup().value(),
        "form" => view_object(&view),
        "dto" => php_array!["entities" => selected],
        "back" => kind.route,
    ];
    let template = "timesheet/multi-update.html.twig";
    render(services, request, template, parameters)
}

/// `multiDeleteAction()`. A record that the user cannot delete stays.
pub(super) fn delete(
    kind: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, &kind.permission("delete"))?;
    let page = FormPage::new(kind, services, request)?;
    let form = batch_form(kind, services, &*page.factory)?;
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
    redirect_to_route(services, request, kind.route)
}
