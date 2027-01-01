//! `API/AbsenceApiController.php`.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, number_of};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::filter::{
    FILTER_NULL_ON_FAILURE, FILTER_VALIDATE_BOOL, filter_var,
};
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::ContentValue;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::access::{find, not_found, require};
use crate::approval::Approval;
use crate::contract::group_of;
use crate::controller::find_absence;
use crate::error::Problem;
use crate::model::{Absence, DAY, Kind, current_year, today};
use crate::page::{Page, json};
use crate::settings::Settings;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\API\\AbsenceApiController";
const PERMISSION: &str = "absence";
const SIGNED_IN: &str = "IS_AUTHENTICATED_REMEMBERED";
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;
const OK: i64 = 200;
const CREATED: i64 = 201;
const NO_CONTENT: i64 = 204;
const BAD_REQUEST: i64 = 400;

/// The key of the text with the reason of a refusal.
type Refusal = &'static str;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = || vec![Parameter::new("id").typed("int")];
    let list = |name, body: Body| action(services, CLASS, name, Vec::new(), body);
    Class::new(CLASS)
        .with_method(list("types", types))
        .with_method(list("list", absences))
        .with_method(list("create", create))
        .with_method(list("publicHolidays", public_holidays))
        .with_method(list("publicHolidaysCalendar", public_holidays))
        .with_method(action(services, CLASS, "update", id(), update))
        .with_method(action(services, CLASS, "delete", id(), delete))
        .with_method(action(services, CLASS, "requestApproval", id(), request))
        .with_method(action(services, CLASS, "approve", id(), approve))
        .with_method(action(services, CLASS, "reject", id(), reject))
}

fn id(arguments: &[Value]) -> i64 {
    arguments.get(1).map_or(0, to_int)
}

/// `serializeAbsence($absence)`.
fn serialized(absence: &Absence) -> Value {
    php_array![
        "id" => absence.id.map_or(Value::Null, Value::from),
        "user" => absence.user,
        "type" => absence.kind.name(),
        "status" => absence.status.name(),
        "startDate" => absence.start.as_str(),
        "endDate" => absence.end.as_str(),
        "halfDay" => absence.is_half_day,
        "duration" => absence.duration.map_or(Value::Null, Value::from),
        "comment" => absence.comment.as_deref().map_or(Value::Null, Value::from),
    ]
    .into()
}

/// `error($message)`.
fn refuse(page: &Page<'_>, key: &str) -> Result<Response, Throwable> {
    json(
        php_array!["message" => page.message(key)?].into(),
        BAD_REQUEST,
    )
}

/// `$request->query->getInt('year', (int) date('Y'))`.
fn year(request: &RequestHandle) -> Result<i64, Throwable> {
    request.with(|request| {
        if request.query().has("year") {
            number_of(request.query(), "year")
        } else {
            Ok(current_year())
        }
    })
}

/// `types()`.
fn types(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let mut types = PhpArray::new();
    for (position, kind) in (0..).zip(Kind::ALL) {
        let values = php_array![
            "value" => kind.name(),
            "label" => page.text(&kind.label())?,
            "requiresApproval" => kind.requires_approval(),
        ];
        types.insert(Key::Int(position), values.into());
    }
    json(types.into(), OK)
}

/// `list()`.
fn absences(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let (year, wanted) = (year(request)?, page.number("user")?);
    let access = &page.access;
    let mut user = access.user.id();
    if wanted > 0 && wanted != user {
        require(access.can_list_others()?)?;
        user = find(services, wanted)?
            .ok_or_else(|| not_found("Not Found"))?
            .id();
        require(access.can_access(user)?)?;
    }
    let absences = page.store().absences_of_year(user, year);
    let absences = absences.map_err(throwable)?;
    json(PhpArray::list(absences.iter().map(serialized)).into(), OK)
}

/// The JSON object or list that the client sent.
fn sent(request: &RequestHandle) -> Result<Option<PhpArray>, Throwable> {
    let content = request.with_mut(|request| request.get_content(false));
    let ContentValue::String(content) = content.map_err(throwable)? else {
        return Ok(None);
    };
    let data = decode_assoc(&content, DEPTH, false).ok();
    Ok(data.and_then(|data| data.as_array().cloned()))
}

/// A field, if it has a value.
fn field<'a>(data: &'a PhpArray, name: &str) -> Option<&'a Value> {
    data.get(&Key::from(name)).filter(|value| !value.is_null())
}

/// `parseDate($value)`.
fn date(value: &Value) -> Result<String, Refusal> {
    let refusal = "holiday.error.invalid_date";
    let Value::String(text) = value else {
        return Err(refusal);
    };
    let text = text.to_string_lossy().into_owned();
    DateTimeImmutable::create_from_format("!Y-m-d", &text, None)
        .ok()
        .filter(|date| date.format(DAY) == text)
        .map(|_| text)
        .ok_or(refusal)
}

/// `readFields($absence, $data)`.
fn read(absence: &mut Absence, data: &PhpArray) -> Result<(), Refusal> {
    if let Some(kind) = field(data, "type") {
        let kind = match kind {
            Value::String(name) => Kind::of(&name.to_string_lossy()),
            _ => None,
        };
        absence.kind = kind.ok_or("holiday.error.invalid_type")?;
    }
    if let Some(start) = field(data, "startDate") {
        absence.start = date(start)?;
    }
    if let Some(end) = field(data, "endDate") {
        absence.end = date(end)?;
    }
    if let Some(half_day) = field(data, "halfDay") {
        let flags = Value::Int(FILTER_NULL_ON_FAILURE);
        match filter_var(half_day, FILTER_VALIDATE_BOOL, &flags) {
            Ok(Value::Bool(is_half_day)) => absence.is_half_day = is_half_day,
            _ => return Err("holiday.error.invalid_half_day"),
        }
    }
    if let Some(duration) = data.get(&Key::from("duration")) {
        absence.duration = match duration {
            Value::Null => None,
            Value::Int(_) | Value::Float(_) => Some(to_int(duration)),
            Value::String(text) if is_numeric(text.as_bytes()) => Some(to_int(duration)),
            _ => return Err("holiday.error.invalid_duration"),
        };
    }
    if let Some(comment) = data.get(&Key::from("comment")) {
        absence.comment = match comment {
            Value::Null => None,
            Value::String(text) => Some(text.to_string_lossy().into_owned()),
            _ => return Err("holiday.error.invalid_comment"),
        };
    }
    Ok(())
}

/// Does a step of the approval, and gives its result as the answer.
fn run(
    page: &Page<'_>,
    absence: &mut Absence,
    status: i64,
    step: impl FnOnce(&Approval<'_>, &mut Absence) -> Result<(), Problem>,
) -> Result<Response, Throwable> {
    let services = page.services();
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let approval = Approval {
        services,
        settings: &settings,
    };
    match step(&approval, absence) {
        Ok(()) => json(serialized(absence), status),
        Err(problem) => refuse(page, problem.key()?),
    }
}

/// `create()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let Some(mut data) = sent(request)? else {
        return refuse(&page, "holiday.error.invalid_json");
    };
    let access = &page.access;
    let own = access.user.id();
    let wanted = field(&data, "user").filter(|user| user.is_truthy());
    let wanted = wanted.map(to_int).filter(|user| *user != own);
    let user = match wanted {
        Some(wanted) => {
            require(access.can_edit_others()?)?;
            let user = find(services, wanted)?;
            user.ok_or_else(|| not_found("Not Found"))?.id()
        }
        None => own,
    };
    require(access.can_edit(user)?)?;
    let mut absence = Absence::new(user, &today());
    if field(&data, "endDate").is_none() {
        let start = field(&data, "startDate").cloned().unwrap_or_default();
        data.insert("endDate", start);
    }
    if let Err(refusal) = read(&mut absence, &data) {
        return refuse(&page, refusal);
    }
    run(&page, &mut absence, CREATED, |approval, absence| {
        approval.create(absence, own)
    })
}

/// `update($absence)`.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let previous = find_absence(services, id(arguments))?;
    let page = Page::open(services, request)?;
    require(page.access.can_edit(previous.user)?)?;
    let Some(data) = sent(request)? else {
        return refuse(&page, "holiday.error.invalid_json");
    };
    let has_value = ["type", "startDate", "endDate", "halfDay"];
    let has_value = has_value.iter().any(|name| field(&data, name).is_some());
    let has_detail = ["duration", "comment"];
    let has_detail = has_detail
        .map(Key::from)
        .iter()
        .any(|name| data.contains_key(name));
    if !has_value && !has_detail {
        return refuse(&page, "holiday.error.no_field");
    }
    let mut absence = previous.clone();
    if let Err(refusal) = read(&mut absence, &data) {
        return refuse(&page, refusal);
    }
    let user = page.access.user.id();
    run(&page, &mut absence, OK, |approval, absence| {
        approval.update(absence, &previous, user)
    })
}

/// `delete($absence)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let absence = find_absence(services, id(arguments))?;
    let page = Page::open(services, request)?;
    require(page.access.can_delete(&absence)?)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let approval = Approval {
        services,
        settings: &settings,
    };
    if let Err(problem) = approval.delete(&absence) {
        return refuse(&page, problem.key()?);
    }
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(None::<&str>, NO_CONTENT, headers).map_err(throwable)
}

/// `requestApproval($absence)`.
fn request(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mut absence = find_absence(services, id(arguments))?;
    let page = Page::open(services, request)?;
    require(page.access.can_edit(absence.user)?)?;
    if !absence.kind.requires_approval() {
        return refuse(&page, "holiday.error.no_approval_needed");
    }
    run(&page, &mut absence, OK, |approval, absence| {
        approval.validate(absence)?;
        approval.request(absence, true)
    })
}

/// `approve($absence)`.
fn approve(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mut absence = find_absence(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    require(page.access.can_approve(absence.user)?)?;
    let user = page.access.user.id();
    run(&page, &mut absence, OK, |approval, absence| {
        approval.approve(absence, user)
    })
}

/// `reject($absence)`.
fn reject(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mut absence = find_absence(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    require(page.access.can_approve(absence.user)?)?;
    let user = page.access.user.id();
    run(&page, &mut absence, OK, |approval, absence| {
        approval.reject(absence, user)
    })
}

/// `publicHolidays()`.
fn public_holidays(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, SIGNED_IN)?;
    let (store, year) = (page.store(), year(request)?);
    let Some(group) = group_of(store, &page.access.user).map_err(throwable)? else {
        return json(PhpArray::new().into(), OK);
    };
    let holidays = store.holidays_of_year(group.id, year).map_err(throwable)?;
    let holidays = holidays.iter().map(|holiday| {
        let values = php_array![
            "id" => holiday.id,
            "date" => holiday.date.as_str(),
            "name" => holiday.name.as_str(),
            "halfDay" => holiday.is_half_day,
            "group" => group.name.as_str(),
        ];
        Value::from(values)
    });
    json(PhpArray::list(holidays).into(), OK)
}
