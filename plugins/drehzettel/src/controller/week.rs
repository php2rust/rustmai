//! `Controller/WeekController.php`.

use std::sync::Arc;

use kimai_rs::controller::{flash, locale};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::format::date_formatter;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{id, number, numbers, period};
use crate::domain::pdf_options::PdfOptions;
use crate::domain::period::{Period, today};
use crate::domain::units;
use crate::film::{Drafts, week_of};
use crate::form::WEEK_TOKEN;
use crate::model::{Engagement, local_date};
use crate::notes::Writer;
use crate::page::{OWN, Page, Target};
use crate::sheet::Sheet;

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\WeekController";
pub(super) const WEEK: &str = "drehzettel_week";
pub(super) const WEEK_KEY: &str = "stats.workingTimeWeekShort";
const MONTH_PATTERN: &str = "LLLL y";
const OK: i64 = 200;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let week = ["id", "year", "week"];
    let month = ["id", "year", "month"];
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(method("week", &week, show_week))
        .with_method(method("month", &month, show_month))
        .with_method(method("save", &week, save))
        .with_method(method("azvDay", &week, free_day))
        .with_method(method("preview", &week, preview))
        .with_method(method("pdf", &week, week_sheet))
        .with_method(method("monthPdf", &month, month_sheet))
}

/// The values for the address of a week or a month.
pub(super) fn values(id: i64, name: &str, [year, part]: [i64; 2]) -> PhpArray {
    php_array!["id" => id, "year" => year, name => part]
}

/// `week($id, $year, $week)`.
fn show_week(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = if let (Some(year), Some(week)) = (number(arguments, 2), number(arguments, 3)) {
        [year, week]
    } else {
        week_of(&local_date("today").map_err(throwable)?)
    };
    let view = page
        .film()
        .week_page(services, &engagement, week, &Drafts::new())?;
    let title = page.trans(WEEK_KEY, &php_array!["%week%" => week[1]])?;
    let payload = php_array![
        "engagement" => engagement.value().map_err(throwable)?,
        "view" => view.clone(),
    ];
    let parameters = php_array![
        "page_setup" => page.setup(WEEK, Some(&title), payload)?,
        "v" => view,
    ];
    page.render("week", parameters)
}

/// `month($id, $year, $month)`.
fn show_month(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let today = today(&engagement.zone).map_err(throwable)?;
    let part = |position, format| {
        let given = number(arguments, position);
        given.unwrap_or_else(|| units::number(&today, format))
    };
    let month = [part(2, "Y"), part(3, "n")];
    let view = page.film().month_page(&engagement, month);
    let view = view.map_err(throwable)?;
    let title = || {
        let first = Period::month(month, &engagement.zone)?.from;
        let first = local_date(&units::key(&first))?;
        let zone = first.get_timezone().get_name();
        let formatter = date_formatter(&locale(request), &zone, MONTH_PATTERN)?;
        formatter.format_datetime(&first).map_err(units::refused)
    };
    let title = title().map_err(throwable)?;
    let payload = php_array![
        "engagement" => engagement.value().map_err(throwable)?,
        "view" => view.clone(),
    ];
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_month", Some(&title), payload)?,
        "v" => view,
    ];
    page.render("month", parameters)
}

/// The days of the week that the user sent, with their fields.
fn sent_days(
    page: &Page<'_>,
    period: &Period,
) -> Result<Vec<(DateTimeImmutable, PhpArray)>, Throwable> {
    let sent = page
        .request
        .with(|request| request.request().all_of("day"))
        .map_err(throwable)?;
    let days = sent.iter().filter_map(|(day, fields)| {
        let Key::Str(day) = day else {
            return None;
        };
        let day = period.day(&day.to_string_lossy())?;
        let fields = fields.as_array().cloned();
        Some((day, fields.unwrap_or_default()))
    });
    Ok(days.collect())
}

/// `save($id, $year, $week)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = period(arguments);
    let back = Target::new(WEEK, values(engagement.id, "week", week));
    if !page.has_token(WEEK_TOKEN)? {
        page.flash_error("action.update.error")?;
        return page.redirect(back);
    }
    let days = Period::week(week, &engagement.zone).map_err(throwable)?;
    let film = page.film();
    let records = services.timesheet_service(request, &page.user)?;
    let writer = Writer {
        services,
        records: &records,
    };
    let mut is_refused = false;
    for (date, fields) in sent_days(&page, &days)? {
        let draft = film.draft(&engagement, &date, &fields).map_err(throwable)?;
        let note = draft.note.as_deref();
        is_refused |= film.refuses_note(services, &engagement, &date, note)?;
        let day = units::key(&date);
        page.store()
            .save_film_day(engagement.id, &day, &draft.fields)
            .map_err(throwable)?;
        film.write_note(writer, &engagement, &date, note)?;
    }
    page.flash_success("action.update.success")?;
    if is_refused {
        flash(request, "warning", &page.text("drehzettel.note.refused")?)?;
    }
    page.redirect(back)
}

/// `azvDay($id, $year, $week)`.
fn free_day(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = period(arguments);
    let days = Period::week(week, &engagement.zone).map_err(throwable)?;
    let day = |name: &str| {
        let value = request.with(|request| request.request().get_string(name, ""));
        let value = value.map_err(throwable)?;
        Ok::<_, Throwable>(days.day(&value.to_string_lossy()))
    };
    let (take, give_back) = (day("take")?, day("give_back")?);
    let mut is_done = false;
    if page.has_token(WEEK_TOKEN)? {
        if let Some(day) = take {
            is_done = page.film().take(&engagement, &day).map_err(throwable)?;
        }
        if let Some(day) = give_back {
            let given = page
                .store()
                .delete_free_day(engagement.id, &units::key(&day));
            given.map_err(throwable)?;
            is_done = true;
        }
    }
    if is_done {
        page.flash_success("action.update.success")?;
    } else {
        page.flash_error("action.update.error")?;
    }
    page.redirect(Target::new(WEEK, values(engagement.id, "week", week)))
}

/// `preview($id, $year, $week)`.
fn preview(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = period(arguments);
    let days = Period::week(week, &engagement.zone).map_err(throwable)?;
    let film = page.film();
    let mut drafts = Drafts::new();
    for (date, fields) in sent_days(&page, &days)? {
        let draft = film.draft(&engagement, &date, &fields).map_err(throwable)?;
        drafts.insert(units::key(&date), draft);
    }
    let view = film.week_page(services, &engagement, week, &drafts)?;
    page.render("_week_table", php_array!["v" => view])
}

/// `optionsFromQuery($request, $default)`.
fn options(request: &RequestHandle, default: &PdfOptions) -> Result<PdfOptions, Throwable> {
    let list = |name: &str| {
        let sent = request.with(|request| request.query().get(name, "".into()));
        let sent = text(&sent.map_err(throwable)?).unwrap_or_default();
        let names = sent.split(',').filter(|name| !matches!(*name, "" | "0"));
        Ok::<_, Throwable>(names.map(str::to_owned).collect::<Vec<_>>())
    };
    let (with, without) = (list("with")?, list("without")?);
    if with.is_empty() && without.is_empty() {
        return Ok(default.clone());
    }
    Ok(default.changed(&with, &without))
}

/// `pdfResponse($filename, $content)`.
fn answer(sheet: Sheet) -> Result<Response, Throwable> {
    let place = format!("inline; filename=\"{}\"", sheet.name);
    let headers = [
        ("Content-Type", "application/pdf"),
        ("Content-Disposition", place.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(sheet.content), OK, headers).map_err(throwable)
}

fn sheet(page: &Page<'_>, engagement: &Engagement, period: &Period) -> Result<Response, Throwable> {
    let options = options(page.request, &engagement.pdf_options)?;
    let film = page.film();
    answer(film.sheet(page.services, engagement, period, &options, None)?)
}

/// `pdf($id, $year, $week)`.
fn week_sheet(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = Period::week(period(arguments), &engagement.zone);
    sheet(&page, &engagement, &week.map_err(throwable)?)
}

/// `monthPdf($id, $year, $month)`.
fn month_sheet(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let month = Period::month(period(arguments), &engagement.zone);
    sheet(&page, &engagement, &month.map_err(throwable)?)
}
