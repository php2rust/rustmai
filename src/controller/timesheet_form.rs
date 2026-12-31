//! `create()`, `edit()` and `duplicate()` of
//! `src/Controller/TimesheetAbstractController.php`: the pages with the form
//! for one record.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory::FormFactory;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::form_page::{self, UPDATE_ERROR, UPDATE_SUCCESS};
use super::timesheet::{Records, TEAM};
use super::{deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{TIMESHEET, USER};
use crate::error::{message, throwable};
use crate::form::timesheet::{TIMESHEET_MULTI_USER_EDIT_FORM, TIMESHEET_PRE_CREATE_FORM};
use crate::form::toolbar::timesheet::selected;
use crate::own_field;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::timesheet::record::Timesheet;
use crate::timesheet::service::{Error, TimesheetService};
use crate::user::User;

/// What the pages with a form use.
pub(super) struct FormPage<'a> {
    pub(super) records: &'static Records,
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

/// The record of the argument `id`, if the user has the permission for the
/// page and for the record.
pub(super) fn granted_record(
    services: &Services,
    arguments: &[Value],
    permission: Option<&str>,
    attribute: &str,
) -> Result<Timesheet, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let record = Timesheet::from_object(find(services, TIMESHEET, id)?);
    if let Some(permission) = permission {
        deny_access_unless_granted(services, permission)?;
    }
    super::deny_access_unless_granted_on(services, attribute, &record.value())?;
    Ok(record)
}

/// The address of an action for a stored record.
fn action_url(page: &FormPage<'_>, action: &str, record: &Timesheet) -> Result<Value, Throwable> {
    let id = id(record.object()).map_err(throwable)?;
    let route = page.records.route_of(action);
    url(page.services, &route, php_array!["id" => id])
}

impl<'a> FormPage<'a> {
    pub(super) fn new(
        records: &'static Records,
        services: &'a Arc<Services>,
        request: &'a RequestHandle,
    ) -> Result<Self, Throwable> {
        let user = services.current_user()?;
        let user = user.ok_or_else(|| message("the form needs a user"))?;
        Ok(Self {
            records,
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
        let value = record.value();
        let is_granted = |attribute| self.services.is_granted_on(attribute, &value);
        let mut options = self.options(action)?;
        for (option, attribute) in [
            ("include_rate", "edit_rate"),
            ("include_exported", "edit_export"),
            ("include_billable", "edit_billable"),
        ] {
            options.insert(option, is_granted(attribute)?.into());
        }
        self.factory
            .create(self.records.form, value.clone(), options)
            .map_err(throwable)
    }

    /// The options that each form for a record has.
    fn options(&self, action: Value) -> Result<PhpArray, Throwable> {
        let configuration = &self.services.configuration;
        let mode = TrackingMode::active(configuration).map_err(throwable)?;
        Ok(php_array![
            "action" => action,
            "include_user" => self.records.is_team(),
            "allow_begin_datetime" => mode.can_edit_begin(),
            "allow_end_datetime" => mode.can_edit_end(),
            "allow_duration" => mode.can_edit_duration(),
            "duration_minutes" => configuration.duration_increment_minutes(),
            "timezone" => self.user.timezone(),
            "customer" => true,
        ])
    }

    /// `handleRequest()`; the result tells if the user sent valid data.
    pub(super) fn is_sent(&self, form: &FormRef) -> Result<bool, Throwable> {
        form_page::is_sent(self.request, form)
    }

    /// The message after a change, and the way back to the list.
    pub(super) fn leave(&self) -> Result<Response, Throwable> {
        flash(self.request, "success", UPDATE_SUCCESS)?;
        redirect_to_route(self.services, self.request, self.records.route)
    }

    /// `flashException($exception, $translationKey)`.
    pub(super) fn flash_error(&self, error: &Error, key: &str) -> Result<(), Throwable> {
        form_page::flash_error(self.request, &error.message(), key)
    }

    /// `handleFormUpdateException($exception, $form)`: the form shows the
    /// rules that a record breaks.
    pub(super) fn show_error(&self, error: &Error, form: &FormRef) -> Result<(), Throwable> {
        match error {
            Error::Invalid(violations) | Error::CannotStop(violations) => {
                form_page::add_violations(form, violations)
            }
            error => self.flash_error(error, UPDATE_ERROR),
        }
    }

    /// The page. With `has_frame`, it has a title and a button to go back.
    fn show(
        &self,
        record: &Timesheet,
        form: &FormRef,
        has_frame: bool,
    ) -> Result<Response, Throwable> {
        let view = form.create_view(None).map_err(throwable)?;
        let mode = TrackingMode::active(&self.services.configuration);
        let mut parameters = php_array![
            "timesheet" => record.value(),
            "form" => view_object(&view),
            "template" => mode.map_err(throwable)?.template(),
        ];
        if has_frame {
            parameters.insert("page_setup", self.records.page_setup().value());
            parameters.insert("route_back", self.records.route.into());
        }
        let template = "timesheet/edit.html.twig";
        render(self.services, self.request, template, parameters)
    }
}

/// `createAction()`.
pub(super) fn create(
    records: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, &records.permission("create"))?;
    let page = FormPage::new(records, services, request)?;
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
            php_array!["include_user" => records.is_team()],
        )
        .map_err(throwable)?;
    first
        .submit(Value::Array(parameters), false)
        .map_err(throwable)?;

    let action = url(services, &records.route_of("create"), PhpArray::new())?;
    let save = |record: &_| page.service.save(record);
    save_new(&page, &record, action, true, save)
}

/// `duplicateAction($entry)`.
pub(super) fn duplicate(
    records: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let permission = records.is_team().then(|| records.permission("create"));
    let original = granted_record(services, arguments, permission.as_deref(), "duplicate")?;
    let page = FormPage::new(records, services, request)?;
    let copy = original.duplicate().map_err(throwable)?;
    copy.reset_rates().map_err(throwable)?;
    own_field::load(&services.configuration, copy.object()).map_err(throwable)?;
    let action = action_url(&page, "duplicate", &original)?;
    let save = |copy: &_| page.service.save_copy(copy, &original);
    save_new(&page, &copy, action, false, save)
}

/// Shows the form for a new record, or gives it to `save`.
fn save_new(
    page: &FormPage<'_>,
    record: &Timesheet,
    action: Value,
    has_frame: bool,
    save: impl Fn(&Timesheet) -> Result<(), Error>,
) -> Result<Response, Throwable> {
    let form = page.form(record, action)?;
    if page.is_sent(&form)? {
        match save(record) {
            Ok(()) => return page.leave(),
            Err(error) => page.show_error(&error, &form)?,
        }
    }
    page.show(record, &form, has_frame)
}

/// `editAction($entry)`.
pub(super) fn edit(
    records: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let permission = records.is_team().then(|| records.permission("edit"));
    let record = granted_record(services, arguments, permission.as_deref(), "edit")?;
    let page = FormPage::new(records, services, request)?;
    own_field::load(&services.configuration, record.object()).map_err(throwable)?;
    let action = action_url(&page, "edit", &record)?;
    let form = page.form(&record, action)?;
    if page.is_sent(&form)? {
        match page.service.save(&record) {
            Ok(()) => return page.leave(),
            Err(error) => page.flash_error(&error, UPDATE_ERROR)?,
        }
    }
    page.show(&record, &form, true)
}

/// The users that the form selects, and the members of its teams, each one
/// time.
///
/// Kimai compares the names of the users, so that of two users with the same
/// name only one gets a record.
fn selected_users(form: &FormRef) -> Result<Vec<Object>, Throwable> {
    let entities = |name| {
        let data = form.get(name).and_then(|field| field.get_data());
        data.and_then(|data| selected(&data)).map_err(throwable)
    };
    let mut users = entities("users")?;
    for team in entities("teams")? {
        users.extend(crate::team::users(&team).map_err(throwable)?);
    }
    let mut ids = Vec::new();
    let mut unique = Vec::new();
    for user in users {
        let id = id(&user).map_err(throwable)?;
        if !ids.contains(&id) {
            ids.push(id);
            unique.push(user);
        }
    }
    Ok(unique)
}

/// `handleRequest()` with the rule `TimesheetMultiUser`.
fn is_sent_for_many(request: &RequestHandle, form: &FormRef) -> Result<bool, Throwable> {
    form.handle_request(&RequestObject::value(request.clone()))
        .map_err(throwable)?;
    if !form.is_submitted() {
        return Ok(false);
    }
    if selected_users(form)?.is_empty() {
        let text = "You must select at least one user or team.";
        for name in ["users", "teams"] {
            let field = form.get(name).map_err(throwable)?;
            form_page::add_rule(request, &field, text)?;
        }
    }
    form.is_valid().map_err(throwable)
}

/// Makes a record for each user. The records are stored when all of them are
/// valid.
fn save_for_many(
    page: &FormPage<'_>,
    record: &Timesheet,
    users: &[Object],
    parameters: &PhpArray,
) -> Result<(), Error> {
    let mut copies = Vec::new();
    for user in users {
        let copy = record.create_copy()?;
        copy.set_user(user)?;
        page.service.prepare(&copy, parameters)?;
        page.service.validate(&copy)?;
        copies.push(copy);
    }
    copies.iter().try_for_each(|copy| page.service.save(copy))
}

/// `createForMultiUserAction()`: the same record for many users.
pub(super) fn create_for_many(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, &TEAM.permission("create"))?;
    let page = FormPage::new(&TEAM, services, request)?;
    let user = find(services, USER, page.user.id())?;
    let parameters = request.with(|request| request.query().all().clone());
    let record = Timesheet::new(&user).map_err(throwable)?;
    let prepared = page.service.prepare(&record, &parameters);
    prepared.map_err(throwable)?;

    let action = url(
        services,
        &TEAM.route_of("create_multiuser"),
        PhpArray::new(),
    )?;
    let mut options = page.options(action)?;
    for (option, permission) in [
        ("include_rate", "edit_rate"),
        ("include_exported", "edit_export"),
        ("include_billable", "edit_billable"),
    ] {
        let is_granted = services.is_granted(&TEAM.permission(permission))?;
        options.insert(option, is_granted.into());
    }
    let form = page
        .factory
        .create(TIMESHEET_MULTI_USER_EDIT_FORM, record.value(), options);
    let form = form.map_err(throwable)?;

    if is_sent_for_many(request, &form)? {
        let users = selected_users(&form)?;
        match save_for_many(&page, &record, &users, &parameters) {
            Ok(()) => return page.leave(),
            Err(error) => page.show_error(&error, &form)?,
        }
    }
    page.show(&record, &form, false)
}
