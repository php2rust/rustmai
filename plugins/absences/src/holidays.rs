//! `Controller/HolidaysController.php`: the holidays of the company.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, flash, render, signed_in};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::date_default_timezone_get;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::page::{Source, Texts, day_of, days_of, has_token, redirect, year, year_in};
use crate::store::{BLANKS, Holiday, delete_holiday, holidays_between, save_holiday};
use crate::summary::{date, date_value};
use crate::{ADMIN, HOLIDAYS};

const CLASS: &str = "KimaiPlugin\\AbsencesBundle\\Controller\\HolidaysController";
const MAX_NAME: usize = 150;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "save", vec![], save))
        .with_method(action(services, CLASS, "delete", id, delete))
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let year = year(request, &signed_in(services)?)?;
    let is_copy = Source::Query.text(request, "copy")? == "1";
    let load = |year| holidays_between(&services.database, &days_of(year));
    let holidays = load(year).map_err(throwable)?;
    let proposals = if is_copy {
        let earlier = load(year - 1).map_err(throwable)?;
        proposals(year, &earlier, &holidays)
            .map_err(throwable)?
            .into()
    } else {
        Value::Null
    };
    let row = |holiday: &Holiday| {
        let mut row = holiday.value();
        row.insert("date", holiday.date.as_str().into());
        row.insert("day", date_value(&holiday.date)?);
        Ok::<_, Thrown>(Value::from(row))
    };
    let rows: Result<Vec<_>, _> = holidays.iter().map(row).collect();
    let page = PageSetup::new("absences.holidays.title").with_actions(HOLIDAYS);
    let parameters = php_array![
        "page_setup" => page.value(),
        "year" => year,
        "holidays" => PhpArray::list(rows.map_err(throwable)?),
        "proposals" => proposals,
    ];
    render(
        services,
        request,
        "@Absences/holidays.html.twig",
        parameters,
    )
}

/// `proposals($year, $tz)`: the holidays of the earlier year on the same days.
fn proposals(year: i64, earlier: &[Holiday], existing: &[Holiday]) -> Result<PhpArray, Thrown> {
    let mut proposals = Vec::new();
    for holiday in earlier {
        let day = format!("{year:04}{}", holiday.date.get(4..).unwrap_or_default());
        // 29 February is not in each year.
        let Some(day) = day_of(&day) else {
            continue;
        };
        let is_weekend = matches!(date(&day)?.format("N").as_str(), "6" | "7");
        proposals.push(Value::from(php_array![
            "date" => day.as_str(),
            "day" => date_value(&day)?,
            "name" => holiday.name.as_str(),
            "half_day" => holiday.is_half_day,
            "exists" => existing.iter().any(|holiday| holiday.date == day),
            "weekend" => is_weekend,
        ]));
    }
    Ok(PhpArray::list(proposals))
}

/// The year in the form, or the current one.
fn sent_year(request: &RequestHandle) -> Result<i64, Throwable> {
    let year = Source::Form.number(request, "year")?;
    let current = || year_in(&date_default_timezone_get());
    Ok(if year == 0 { current() } else { year })
}

fn back(services: &Services, year: i64) -> Result<Response, Throwable> {
    redirect(services, HOLIDAYS, php_array!["year" => year])
}

/// The rows in the form: one, or the copies of an earlier year.
fn sent_rows(request: &RequestHandle) -> Result<PhpArray, Throwable> {
    Ok(match Source::Form.any(request, "holidays") {
        Value::Null => {
            let mut row = php_array!["selected" => "1"];
            for name in ["date", "name", "half_day"] {
                row.insert(name, Source::Form.get(request, name)?);
            }
            PhpArray::list([Value::from(row)])
        }
        Value::Array(rows) => rows,
        // One value has no row.
        _ => PhpArray::new(),
    })
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let mut year = sent_year(request)?;
    if !has_token(services, request, "absences_holidays")? {
        return back(services, year);
    }
    let texts = Texts::of(request);
    let (mut saved, mut errors) = (Vec::new(), Vec::new());
    for row in sent_rows(request)?.values().filter_map(Value::as_array) {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let trimmed = |name| {
            let text = text(&field(name)).unwrap_or_default();
            text.trim_matches(BLANKS).to_owned()
        };
        if !matches!(field("selected"), Value::String(selected) if selected == "1") {
            continue;
        }
        let (sent, name) = (trimmed("date"), trimmed("name"));
        let Some(day) = day_of(&sent) else {
            let values = php_array!["%date%" => sent];
            errors.push(texts.message("absences.error.holiday_invalid_date", &values)?);
            continue;
        };
        if name.is_empty() || name.chars().count() > MAX_NAME {
            let values = php_array!["%date%" => texts.date(&day)?];
            errors.push(texts.message("absences.error.holiday_missing_name", &values)?);
            continue;
        }
        let is_half_day = field("half_day").is_truthy();
        save_holiday(&services.database, &day, &name, is_half_day).map_err(throwable)?;
        saved.push(texts.date(&day)?);
        year = to_int(&day.get(..4).unwrap_or_default().into());
    }
    if !saved.is_empty() {
        let values = php_array!["%dates%" => saved.join(", ")];
        let message = texts.message("absences.flash.holidays_saved", &values)?;
        flash(request, "success", &message)?;
    }
    if !errors.is_empty() {
        let values = php_array!["%errors%" => errors.join("; ")];
        let message = texts.message("absences.error.holidays_not_saved", &values)?;
        flash(request, "error", &message)?;
    }
    back(services, year)
}

/// `delete($id, $request)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let year = sent_year(request)?;
    if has_token(services, request, "absences_holidays_delete")? {
        let id = arguments.get(1).map_or(0, to_int);
        delete_holiday(&services.database, id).map_err(throwable)?;
        flash(request, "success", "absences.flash.holiday_deleted")?;
    }
    back(services, year)
}
