//! `create()`, `edit()` and `duplicate()` of
//! `src/Controller/TimesheetAbstractController.php`: the pages with the form
//! for one record.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_error::FormError;
use symfony_form::form_factory::FormFactory;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_translation_contracts::TranslatorInterface as _;

use super::page_setup::PageSetup;
use super::timesheet::{ROUTE, url};
use super::{deny_access_unless_granted, flash, locale, redirect_to_route, render};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{TIMESHEET, USER};
use crate::error::{message, throwable};
use crate::form::timesheet::{TIMESHEET_EDIT_FORM, TIMESHEET_PRE_CREATE_FORM};
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::timesheet::record::Timesheet;
use crate::timesheet::service::{Error, TimesheetService};
use crate::twig::translator::RequestTranslator;
use crate::user::User;

/// The message when a record is not saved.
const UPDATE_ERROR: &str = "action.update.error";

/// What the pages with a form use.
pub(super) struct FormPage<'a> {
    pub(super) services: &'a Arc<Services>,
    request: &'a RequestHandle,
    user: User,
    pub(super) factory: Arc<FormFactory>,
    pub(super) service: TimesheetService,
}

/// The entity with an id, or the page for an address that does not exist.
pub(super) fn find(services: &Services, class: &str, id: i64) -> Result<Object, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let entity = run_now(manager.find(class, Value::Int(id))).map_err(throwable)?;
    entity.ok_or_else(|| {
        let message = format!("\"{class}\" object not found");
        throwable(HttpException::not_found(HttpArgs::message(message)))
    })
}

/// The record of the argument `id`, if the user has the permission for it.
pub(super) fn granted_record(
    services: &Services,
    arguments: &[Value],
    attribute: &str,
) -> Result<Timesheet, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let record = Timesheet::from_object(find(services, TIMESHEET, id)?);
    super::deny_access_unless_granted_on(services, attribute, &record.value())?;
    Ok(record)
}

/// The address of an action for a stored record.
fn action_url(services: &Services, route: &str, record: &Timesheet) -> Result<Value, Throwable> {
    let id = id(record.object()).map_err(throwable)?;
    url(services, route, php_array!["id" => id])
}

impl<'a> FormPage<'a> {
    pub(super) fn new(
        services: &'a Arc<Services>,
        request: &'a RequestHandle,
    ) -> Result<Self, Throwable> {
        let user = services.current_user()?;
        let user = user.ok_or_else(|| message("the form needs a user"))?;
        Ok(Self {
            factory: services.form_factory(request, &user)?,
            service: services.timesheet_service(request, &user)?,
            services,
            request,
            user,
        })
    }

    /// The form for a record, with the fields for which the user has a
    /// permission.
    fn form(&self, record: &Timesheet, action: Value) -> Result<FormRef, Throwable> {
        let configuration = &self.services.configuration;
        let mode = TrackingMode::active(configuration).map_err(throwable)?;
        let value = record.value();
        let is_granted = |attribute| self.services.is_granted_on(attribute, &value);
        let options = php_array![
            "action" => action,
            "include_rate" => is_granted("edit_rate")?,
            "include_exported" => is_granted("edit_export")?,
            "include_billable" => is_granted("edit_billable")?,
            "allow_begin_datetime" => mode.can_edit_begin(),
            "allow_end_datetime" => mode.can_edit_end(),
            "allow_duration" => mode.can_edit_duration(),
            "duration_minutes" => configuration.duration_increment_minutes(),
            "timezone" => self.user.timezone(),
            "customer" => true,
        ];
        self.factory
            .create(TIMESHEET_EDIT_FORM, value.clone(), options)
            .map_err(throwable)
    }

    /// `handleRequest()`; the result tells if the user sent valid data.
    pub(super) fn is_sent(&self, form: &FormRef) -> Result<bool, Throwable> {
        form.handle_request(&RequestObject::value(self.request.clone()))
            .map_err(throwable)?;
        Ok(form.is_submitted() && form.is_valid().map_err(throwable)?)
    }

    /// The message after a change, and the way back to the list.
    pub(super) fn leave(&self) -> Result<Response, Throwable> {
        flash(self.request, "success", "action.update.success")?;
        redirect_to_route(self.services, self.request, ROUTE)
    }

    /// `flashException($exception, $translationKey)`.
    pub(super) fn flash_error(&self, error: &Error, key: &str) -> Result<(), Throwable> {
        const DOMAIN: Option<&str> = Some("flashmessages");
        let translator = RequestTranslator::new(locale(self.request));
        let translate = |text: &str, parameters: &PhpArray| {
            let text = translator.trans(Some(text.as_bytes()), parameters, DOMAIN, None);
            text.map(|text| text.to_string_lossy().into_owned())
                .map_err(throwable)
        };
        let reason = translate(&error.message(), &PhpArray::new())?;
        let text = translate(key, &php_array!["%reason%" => reason])?;
        flash(self.request, "error", &text)
    }

    /// `handleFormUpdateException($exception, $form)`: the form shows the
    /// rules that a record breaks.
    pub(super) fn show_error(&self, error: &Error, form: &FormRef) -> Result<(), Throwable> {
        let (Error::Invalid(violations) | Error::CannotStop(violations)) = error else {
            return self.flash_error(error, UPDATE_ERROR);
        };
        for violation in violations.iter() {
            let text = violation.get_message().to_php_string();
            let error = FormError::message(text.to_string_lossy());
            form.add_error(error).map_err(throwable)?;
        }
        Ok(())
    }

    /// The page. With `has_frame`, it has a title and a button to go back.
    fn show(
        &self,
        record: &Timesheet,
        form: &FormRef,
        has_frame: bool,
    ) -> Result<Response, Throwable> {
        let view = form.create_view(None).map_err(throwable)?;
        let mut parameters = php_array![
            "timesheet" => record.value(),
            "form" => view_object(&view),
            "template" => "timesheet/edit-default.html.twig",
        ];
        if has_frame {
            let page = PageSetup::new("timesheet.title").with_help("timesheet.html");
            parameters.insert("page_setup", page.value());
            parameters.insert("route_back", ROUTE.into());
        }
        let template = "timesheet/edit.html.twig";
        render(self.services, self.request, template, parameters)
    }
}

/// `createAction()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_own_timesheet")?;
    let page = FormPage::new(services, request)?;
    let user = find(services, USER, page.user.id())?;
    let parameters = request.with(|request| request.query().all().clone());
    let record = Timesheet::new(&user).map_err(throwable)?;
    let prepared = page.service.prepare(&record, &parameters);
    prepared.map_err(throwable)?;

    // A link can have values for the form.
    let first = page
        .factory
        .create_named(
            "",
            TIMESHEET_PRE_CREATE_FORM,
            record.value(),
            PhpArray::new(),
        )
        .map_err(throwable)?;
    first
        .submit(Value::Array(parameters), false)
        .map_err(throwable)?;

    let action = url(services, "timesheet_create", PhpArray::new())?;
    save_new(&page, &record, action, true)
}

/// `duplicateAction($entry)`.
pub(super) fn duplicate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let original = granted_record(services, arguments, "duplicate")?;
    let page = FormPage::new(services, request)?;
    let copy = original.duplicate().map_err(throwable)?;
    copy.reset_rates().map_err(throwable)?;
    let action = action_url(services, "timesheet_duplicate", &original)?;
    save_new(&page, &copy, action, false)
}

/// Shows the form for a new record, or saves it.
fn save_new(
    page: &FormPage<'_>,
    record: &Timesheet,
    action: Value,
    has_frame: bool,
) -> Result<Response, Throwable> {
    let form = page.form(record, action)?;
    if page.is_sent(&form)? {
        match page.service.save(record) {
            Ok(()) => return page.leave(),
            Err(error) => page.show_error(&error, &form)?,
        }
    }
    page.show(record, &form, has_frame)
}

/// `editAction($entry)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let record = granted_record(services, arguments, "edit")?;
    let page = FormPage::new(services, request)?;
    let action = action_url(services, "timesheet_edit", &record)?;
    let form = page.form(&record, action)?;
    if page.is_sent(&form)? {
        match page.service.save(&record) {
            Ok(()) => return page.leave(),
            Err(error) => page.flash_error(&error, UPDATE_ERROR)?,
        }
    }
    page.show(&record, &form, true)
}
