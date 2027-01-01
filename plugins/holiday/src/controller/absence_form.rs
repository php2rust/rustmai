//! `create()`, `edit()` and `delete()` of `Controller/AbsenceController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::absence::{HELP, PERMISSION, hours, list};
use super::decision::TOKEN;
use super::id;
use crate::access::{not_found, require};
use crate::approval::Approval;
use crate::error::Problem;
use crate::form::{ABSENCE_FORM, property};
use crate::model::{Absence, DAY, Kind, Status, current_year, date_value, today, year_of};
use crate::page::{After, Page, RELOAD, form_view, setup};
use crate::settings::Settings;
use crate::store::Store;

/// The absence with this id.
pub(crate) fn find(services: &Services, id: i64) -> Result<Absence, Throwable> {
    let absence = Store(&services.database).absence(id).map_err(throwable)?;
    absence.ok_or_else(|| not_found("Absence not found"))
}

fn form(page: &Page<'_>, absence: &Absence, action: Value) -> Result<FormRef, Throwable> {
    let duration = absence.duration.map(|seconds| round(hours(seconds), 2));
    let data = StdClass::object(php_array![
        "type" => absence.kind.name(),
        "startDate" => date_value(&absence.start).map_err(throwable)?,
        "endDate" => date_value(&absence.end).map_err(throwable)?,
        "halfDay" => absence.is_half_day,
        "duration" => duration.map_or(Value::Null, Value::from),
        "comment" => absence.comment.as_deref().map_or(Value::Null, Value::from),
    ]);
    page.form(ABSENCE_FORM, data, action)
}

/// A date of a valid form.
pub(super) fn day(data: &Value, name: &str) -> Option<String> {
    let date = property(data, name);
    Some(date_of(&date)?.format(DAY))
}

/// The seconds of a number of hours.
#[expect(
    clippy::cast_possible_truncation,
    reason = "PHP also converts the rounded seconds to an integer"
)]
pub(super) fn seconds(hours: f64) -> i64 {
    round(hours * 3600.0, 0) as i64
}

/// Writes the data of a valid form.
fn fill(absence: &mut Absence, form: &FormRef) -> Result<(), Throwable> {
    let data = form.get_data().map_err(throwable)?;
    let kind = text(&property(&data, "type"));
    absence.kind = kind
        .and_then(|kind| Kind::of(&kind))
        .unwrap_or(absence.kind);
    for (day, name) in [
        (&mut absence.start, "startDate"),
        (&mut absence.end, "endDate"),
    ] {
        if let Some(sent) = self::day(&data, name) {
            *day = sent;
        }
    }
    absence.is_half_day = property(&data, "halfDay").is_truthy();
    let duration = property(&data, "duration");
    absence.duration = (!duration.is_null()).then(|| seconds(to_float(&duration)));
    absence.comment = text(&property(&data, "comment"));
    Ok(())
}

/// `addServiceError($form, $exception)`.
fn add_problem(page: &Page<'_>, form: &FormRef, problem: Problem) -> Result<(), Throwable> {
    let key = problem.key()?;
    let field = match key {
        "holiday.error.end_before_start" | "holiday.error.range_too_long" => Some("endDate"),
        "holiday.error.invalid_duration" => Some("duration"),
        "holiday.error.comment_required" => Some("comment"),
        "holiday.error.half_day_not_allowed" => Some("halfDay"),
        _ => None,
    };
    let field = field.filter(|field| form.has(field));
    page.add_error(form, field, key)
}

/// `renderAbsenceForm($form, $absence, $year)`.
fn show(
    page: &Page<'_>,
    form: &FormRef,
    absence: &Absence,
    year: i64,
) -> Result<Response, Throwable> {
    let title = match absence.id {
        Some(_) => "holiday.absence.edit",
        None => "holiday.absence.create",
    };
    let user = page.access.value(absence.user)?;
    let back = list(page, year, absence.user);
    let parameters = php_array![
        "page_setup" => setup(title, HELP),
        "absence" => absence.value(user.clone()).map_err(throwable)?,
        "form" => form_view(form)?,
        "target_user" => user,
        "back" => page.url(back.route, back.values)?,
    ];
    page.render("absence/edit", parameters)
}

/// `create()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let user = page.access.target(request)?.id();
    require(page.access.can_edit(user)?)?;
    let mut absence = Absence::new(user, &today());
    let action = php_array!["user" => page.access.parameter(user)];
    let action = page.url("holiday_absence_create", action)?;
    let form = form(&page, &absence, action)?;
    if is_sent(request, &form)? {
        fill(&mut absence, &form)?;
        let settings = Settings::load(&services.database).map_err(throwable)?;
        let approval = Approval {
            services,
            settings: &settings,
        };
        match approval.create(&mut absence, page.access.user.id()) {
            Ok(()) => return page.done(list(&page, year_of(&absence.start), user), After::Open),
            Err(problem) => add_problem(&page, &form, problem)?,
        }
    }
    show(&page, &form, &absence, current_year())
}

/// `edit($absence)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let previous = find(services, id(arguments))?;
    let page = Page::open(services, request)?;
    require(page.access.can_edit(previous.user)?)?;
    let action = php_array!["id" => id(arguments)];
    let action = page.url("holiday_absence_edit", action)?;
    let form = form(&page, &previous, action)?;
    if is_sent(request, &form)? {
        let mut absence = previous.clone();
        fill(&mut absence, &form)?;
        let settings = Settings::load(&services.database).map_err(throwable)?;
        let approval = Approval {
            services,
            settings: &settings,
        };
        match approval.update(&mut absence, &previous, page.access.user.id()) {
            Ok(()) => {
                let was_approved = previous.status == Status::Approved;
                if was_approved && absence.status == Status::Requested {
                    page.flash_result(&page.message("holiday.absence.edit.reapproval")?)?;
                }
                let target = list(&page, year_of(&absence.start), absence.user);
                return page.done(target, After::Stay);
            }
            Err(problem) => add_problem(&page, &form, problem)?,
        }
    }
    show(&page, &form, &previous, year_of(&previous.start))
}

/// `delete($absence)`.
pub(super) fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let absence = find(services, id(arguments))?;
    let page = Page::open(services, request)?;
    require(page.access.can_delete(&absence)?)?;
    let action = page.url("holiday_absence_delete", php_array!["id" => id(arguments)])?;
    let form = page.plain_form(TOKEN, action, RELOAD)?;
    let target = list(&page, year_of(&absence.start), absence.user);
    if page.is_post() {
        page.check_token(TOKEN)?;
        let settings = Settings::load(&services.database).map_err(throwable)?;
        let approval = Approval {
            services,
            settings: &settings,
        };
        match approval.delete(&absence) {
            Ok(()) => {
                page.flash_success("action.delete.success")?;
                return page.done(target, After::Stay);
            }
            Err(problem) => add_problem(&page, &form, problem)?,
        }
    }
    let user = page.access.value(absence.user)?;
    let parameters = php_array![
        "page_setup" => setup("holiday.absence.delete", HELP),
        "absence" => absence.value(user).map_err(throwable)?,
        "form" => form_view(&form)?,
        "back" => page.url(target.route, target.values)?,
    ];
    page.render("absence/delete", parameters)
}
