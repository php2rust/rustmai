//! `src/Controller/CalendarController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::date_default_timezone_get;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::user::user_interface::user_value;

use super::entity_pages::signed_in;
use super::page_setup::PageSetup;
use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, render, url};
use crate::calendar;
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::toolbar::calendar::CALENDAR_TOOLBAR_FORM;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::user::User;

const CLASS: &str = "App\\Controller\\CalendarController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "userCalendar", vec![], show))
}

/// The data of a field. A field that was not sent, or with a value that it
/// cannot read, has the one from before.
pub(super) fn data(form: &FormRef, name: &str, before: Value) -> Result<Value, Throwable> {
    if !form.has(name) {
        return Ok(before);
    }
    let field = form.get(name).map_err(throwable)?;
    if !field.is_submitted() || !field.is_synchronized() {
        return Ok(before);
    }
    field.get_data().map_err(throwable)
}

/// The user whose records the page shows.
pub(super) struct Profile {
    pub(super) user: User,
    /// The user for the template, which compares it with `app.user`.
    pub(super) value: Value,
    pub(super) is_other: bool,
}

impl Profile {
    pub(super) fn of(services: &Services, selected: &Value) -> Result<Self, Throwable> {
        let current = signed_in(services)?;
        if let Value::Object(entity) = selected {
            let user = User::from_entity(entity).map_err(throwable)?;
            if user.id() != current.id() {
                return Ok(Self {
                    user,
                    value: selected.clone(),
                    is_other: true,
                });
            }
        }
        let value = services.user()?.as_ref().map_or(Value::Null, user_value);
        Ok(Self {
            user: current,
            value,
            is_other: false,
        })
    }
}

/// `userCalendar()`. The address can also have a name, which has no effect.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let current = signed_in(services)?;
    let today = DateTimeFactory::for_user(&current).and_then(|dates| dates.date("now"));
    let today = today.map_err(throwable)?;
    // The field has the day in the time zone of the request, which is another
    // one when that of the user is a default value.
    let day = DateTime::object(today.set_timezone(&date_default_timezone_get()));
    let today = DateTime::object(today);
    let initial = calendar::view(
        current
            .preference("calendar_initial_view")
            .unwrap_or_default(),
    );
    let entity = Value::Object(find(services, USER, current.id())?);

    let factory = services.form_factory(request, &current)?;
    let defaults = php_array![
        "date" => day,
        "view" => initial,
        "user" => entity.clone(),
    ];
    let options = php_array![
        "method" => "GET",
        "action" => url(services, "calendar", PhpArray::new())?,
        "change_user" => services.is_granted("view_other_timesheet")?,
    ];
    let form = factory
        .create_named(
            "",
            CALENDAR_TOOLBAR_FORM,
            StdClass::object(defaults),
            options,
        )
        .map_err(throwable)?;
    let submitted = request.with(|request| request.query().all().clone());
    form.submit(submitted.into(), false).map_err(throwable)?;
    let date = data(&form, "date", today)?;
    let view = text(&data(&form, "view", initial.into())?).unwrap_or_default();
    let profile = Profile::of(services, &data(&form, "user", entity)?)?;

    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    let dates = DateTimeFactory::for_user(&profile.user).map_err(throwable)?;
    // The script calculates the time now for each new record.
    let begin = text(&services.configuration.find("timesheet.default_begin"));
    let begin = begin.unwrap_or_default();
    let default_start = if begin == "now" {
        Value::Null
    } else {
        let begin = dates.date(&begin).map_err(throwable)?;
        begin.format("H:i:s").into()
    };
    let permission = if profile.is_other {
        "create_other_timesheet"
    } else {
        "create_own_timesheet"
    };
    let is_punch_mode = !mode.can_edit_duration() && !mode.can_edit_begin() && !mode.can_edit_end();
    let drag_and_drop = if mode.can_edit_begin() && services.is_granted(permission)? {
        calendar::drag_and_drop(
            &services.database,
            &services.configuration,
            &profile.user,
            &services.viewer(&current)?,
        )
        .map_err(throwable)?
    } else {
        PhpArray::new()
    };

    let now = dates.date("now").map_err(throwable)?;
    let form = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("calendar").with_help("calendar.html").value(),
        "initial_view" => calendar::view(&view),
        "initial_date" => date,
        "form" => view_object(&form),
        "user" => profile.value,
        "config" => calendar::configuration(&services.configuration, &current),
        "dragAndDrop" => drag_and_drop,
        "google" => calendar::google(&services.configuration, &profile.user),
        "sources" => calendar::sources(services, &profile.user)?,
        "now" => DateTime::object(now),
        "defaultStartTime" => default_start,
        "is_punch_mode" => is_punch_mode,
        "can_edit_begin" => mode.can_edit_begin(),
        // The original also uses the rule for the begin here.
        "can_edit_end" => mode.can_edit_begin(),
        "can_edit_duration" => mode.can_edit_duration(),
    ];
    render(services, request, "calendar/user.html.twig", parameters)
}
