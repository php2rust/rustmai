//! `Controller/EntitlementsController.php`: the days of vacation of each user.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, flash, render, signed_in};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::entity::set_preference;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::model::{VACATION, kind};
use crate::page::{Source, Texts, days_of, has_token, redirect, year_in, zone_of};
use crate::people::{People, Person, VACATION_DAYS};
use crate::store::{BLANKS, absences_between};
use crate::summary::{Described, balance};
use crate::{ADMIN, ENTITLEMENTS};

const CLASS: &str = "KimaiPlugin\\AbsencesBundle\\Controller\\EntitlementsController";
const MAX_DAYS: f64 = 60.0;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "save", vec![], save))
}

/// The table: each user with the vacation of the year.
fn rows(services: &Services, year: i64) -> Result<PhpArray, Thrown> {
    let database = &services.database;
    let people = People::everyone(database)?;
    let vacation: Vec<_> = kind(VACATION).into_iter().collect();
    let absences = absences_between(database, &days_of(year), &people.ids(), &vacation)?;
    let mut used = Vec::new();
    for absence in absences {
        if let Some(person) = people.get(absence.user) {
            used.push(Described::new(absence, person)?);
        }
    }
    let rows = people.iter().map(|person| {
        let own = used.iter().filter(|row| row.absence.user == person.id);
        Value::from(php_array![
            "person" => Value::Object(person.entity.clone()),
            "value" => person.vacation.map_or(Value::Null, Value::from),
            "balance" => balance(person, own),
        ])
    });
    Ok(PhpArray::list(rows))
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let year = year_in(&zone_of(&signed_in(services)?)?);
    let page = PageSetup::new("absences.entitlements.title").with_actions(ENTITLEMENTS);
    let parameters = php_array![
        "page_setup" => page.value(),
        "rows" => rows(services, year).map_err(throwable)?,
        "year" => year,
    ];
    render(
        services,
        request,
        "@Absences/entitlements.html.twig",
        parameters,
    )
}

/// The number of days in a field: nothing for an empty one. The days are whole
/// or half.
fn days_of_text(text: &str) -> Result<Option<f64>, ()> {
    if text.is_empty() {
        return Ok(None);
    }
    let days = to_float(&text.into());
    let is_valid = is_numeric(text.as_bytes())
        && days > 0.0
        && days <= MAX_DAYS
        && (days * 2.0).fract() == 0.0;
    is_valid.then_some(Some(days)).ok_or(())
}

/// `save($request)`: a wrong number stops all changes.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let back = || redirect(services, ENTITLEMENTS, PhpArray::new());
    if !has_token(services, request, "absences_entitlements")? {
        return back();
    }
    let database = &services.database;
    let people = People::everyone(database).map_err(throwable)?;
    let sent = match Source::Form.any(request, "days") {
        Value::Array(sent) => sent,
        Value::Null => PhpArray::new(),
        value => PhpArray::list([value]),
    };
    let texts = Texts::of(request);
    let mut errors = Vec::new();
    let mut changes: Vec<(&Person, Option<f64>)> = Vec::new();
    for (id, value) in sent.iter() {
        let id = match id {
            Key::Int(id) => *id,
            Key::Str(id) => to_int(&Value::String(id.clone())),
        };
        let Some(person) = people.get(id) else {
            continue;
        };
        let value = text(value).unwrap_or_default();
        let value = value.trim_matches(BLANKS).replace(',', ".");
        match days_of_text(&value) {
            Ok(days) if days == person.vacation => {}
            Ok(days) => changes.push((person, days)),
            Err(()) => errors.push(format!("{} (\"{value}\")", person.name)),
        }
    }
    if !errors.is_empty() {
        let values = php_array!["%values%" => errors.join(", ")];
        let message = texts.message("absences.error.entitlements_invalid", &values)?;
        flash(request, "error", &message)?;
        return back();
    }
    if !changes.is_empty() {
        // Kimai also stores the default preferences of the signed-in user.
        services.prepare_user()?;
    }
    for (person, days) in &changes {
        // The preference is 0 when nobody set the days.
        let days = text(&days.unwrap_or_default().into()).unwrap_or_default();
        set_preference(&person.entity, VACATION_DAYS, Some(&days)).map_err(throwable)?;
        database.store(&person.entity).map_err(throwable)?;
    }
    if changes.is_empty() {
        flash(request, "success", "absences.flash.entitlements_unchanged")?;
    } else {
        let count = i64::try_from(changes.len()).unwrap_or(i64::MAX);
        let values = php_array!["%count%" => count];
        let message = texts.message("absences.flash.entitlements_saved", &values)?;
        flash(request, "success", &message)?;
    }
    back()
}
