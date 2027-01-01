//! `Service/UserIcsTokenService.php`, `Service/UserIcsCalendarBuilder.php` and
//! `Ics/UserIcsController.php`: the calendar of a user for other programs.

use std::sync::Arc;

use kimai_rs::controller::action;
use kimai_rs::date_time_factory::{in_utc, modify, utc_date};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::access::{find, not_found};
use crate::contract::{Contract, is_weekend};
use crate::model::{Absence, DAY, Holiday, current_year, next_day, range_of};
use crate::store::Store;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Ics\\UserIcsController";
/// The bytes of a token, which has two characters for each.
const TOKEN_BYTES: i64 = 24;
/// The most bytes of a line. The next lines begin with a space.
const LINE: usize = 75;
/// The format of a date in the calendar.
const DATE: &str = "Ymd";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let token = Parameter::new("token").typed("string");
    Class::new(CLASS).with_method(action(services, CLASS, "feed", vec![token], feed))
}

/// `regenerateToken($user)`.
pub(crate) fn new_token(store: Store<'_>, user: i64) -> Result<String, Thrown> {
    let token = bin2hex(&random_bytes(TOKEN_BYTES)?);
    let token = String::from_utf8_lossy(&token).into_owned();
    store.save_token(user, &token)?;
    Ok(token)
}

/// `getOrCreateToken($user)`.
pub(crate) fn token_of(store: Store<'_>, user: i64) -> Result<String, Thrown> {
    match store.token(user)? {
        Some(token) => Ok(token),
        None => new_token(store, user),
    }
}

/// `feed($token)`.
fn feed(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let store = Store(&services.database);
    let token = arguments.get(1).and_then(text).unwrap_or_default();
    let user = store.user_of_token(&token).map_err(throwable)?;
    let user = match user {
        Some(id) => find(services, id)?.filter(User::is_enabled),
        None => None,
    };
    let user = user.ok_or_else(|| not_found("Unknown calendar token"))?;
    let calendar = Calendar::build(store, &user).map_err(throwable)?;
    let headers = ResponseHeaderBag::new([
        ("Content-Type", "text/calendar; charset=UTF-8"),
        (
            "Content-Disposition",
            "inline; filename=\"holiday-absences.ics\"",
        ),
        ("Cache-Control", "private, max-age=3600"),
    ]);
    Response::new(Some(calendar), 200, headers.map_err(throwable)?).map_err(throwable)
}

/// The lines of a calendar.
struct Calendar {
    lines: Vec<String>,
    texts: RequestTranslator,
    /// The time of now.
    stamp: String,
}

impl Calendar {
    fn text(&self, key: &str) -> Result<String, Thrown> {
        let none = PhpArray::new();
        let text = self.texts.trans(Some(key.as_bytes()), &none, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// `build($user)`: from the last year to the year after the next one.
    fn build(store: Store<'_>, user: &User) -> Result<String, Thrown> {
        let locale = user.locale();
        let now = text(&in_utc(&DateTimeImmutable::now())?).unwrap_or_default();
        let mut calendar = Self {
            lines: Vec::new(),
            texts: RequestTranslator::new(locale.to_owned()),
            stamp: utc_date(&now)?.format("Ymd\\THis\\Z"),
        };
        let name = calendar.text("holiday.absence.ics.calendar_name")?;
        let name = escape(&format!("{name} — {}", user.display_name()));
        let language: String = locale.chars().take(2).collect();
        calendar.lines.extend([
            "BEGIN:VCALENDAR".to_owned(),
            "VERSION:2.0".to_owned(),
            format!(
                "PRODID:-//Kimai HolidayBundle//{}",
                language.to_ascii_uppercase()
            ),
            "CALSCALE:GREGORIAN".to_owned(),
            "METHOD:PUBLISH".to_owned(),
            fold(&format!("X-WR-CALNAME:{name}")),
        ]);
        let year = current_year();
        let ([from, _], [_, to]) = (range_of(year - 1), range_of(year + 2));
        let contract = Contract::new(store, user)?;
        if let Some(group) = &contract.group {
            for holiday in store.holidays(group.id, &from, &to)? {
                calendar.add_holiday(&holiday)?;
            }
        }
        for absence in store.approved(user.id(), &from, &to)? {
            calendar.add_absence(&absence, &contract)?;
        }
        calendar.lines.push("END:VCALENDAR".to_owned());
        Ok(calendar.lines.join("\r\n") + "\r\n")
    }

    /// `publicHolidayEvent($holiday, $locale)`.
    fn add_holiday(&mut self, holiday: &Holiday) -> Result<(), Thrown> {
        let day = utc_date(&holiday.date)?;
        if is_weekend(&day) {
            return Ok(());
        }
        let mut title = match holiday.name.as_str() {
            "" | "0" => self.text("holiday.menu.public_holidays")?,
            name => name.to_owned(),
        };
        if holiday.is_half_day {
            title = format!(
                "{title} ({})",
                self.text("holiday.public_holiday.half_day")?
            );
        }
        let id = format!("ph-{}@holiday-bundle", holiday.id);
        self.add_event(&id, [&day, &day], &title, None)
    }

    /// `absenceEvents($absence, $locale)`: the comment of a sickness is not in
    /// the calendar.
    fn add_absence(&mut self, absence: &Absence, contract: &Contract<'_>) -> Result<(), Thrown> {
        let mut title = self.text(&absence.kind.label())?;
        if absence.is_half_day {
            title = format!("{title} ({})", self.text("holiday.absence.half_day")?);
        }
        let comment = absence.comment.as_deref();
        let comment = comment.filter(|_| !absence.kind.is_sickness());
        for (part, [start, end]) in contract.ranges(absence)?.iter().enumerate() {
            let id = absence.id.unwrap_or_default();
            let id = format!("absence-{id}-{}@holiday-bundle", part + 1);
            self.add_event(&id, [start, end], &title, comment)?;
        }
        Ok(())
    }

    /// `vevent()`. `last` is the last day of the event.
    fn add_event(
        &mut self,
        id: &str,
        [first, last]: [&DateTimeImmutable; 2],
        title: &str,
        text: Option<&str>,
    ) -> Result<(), Thrown> {
        let end = next_day(last)?.format(DATE);
        self.lines.extend([
            "BEGIN:VEVENT".to_owned(),
            format!("UID:{id}"),
            format!("DTSTAMP:{}", self.stamp),
            format!("DTSTART;VALUE=DATE:{}", first.format(DATE)),
            format!("DTEND;VALUE=DATE:{end}"),
            fold(&format!("SUMMARY:{}", escape(title))),
        ]);
        if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
            let line = fold(&format!("DESCRIPTION:{}", escape(text)));
            self.lines.push(line);
        }
        self.lines.push("END:VEVENT".to_owned());
        Ok(())
    }
}

/// `escapeText($value)`.
fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' | ';' | ',' => escaped.extend(['\\', character]),
            '\n' => escaped.push_str("\\n"),
            '\r' => {}
            _ => escaped.push(character),
        }
    }
    escaped
}

/// `fold($line)`.
fn fold(line: &str) -> String {
    let mut folded = String::with_capacity(line.len());
    let mut length = 0;
    for character in line.chars() {
        if length + character.len_utf8() > LINE {
            folded.push_str("\r\n ");
            length = 1;
        }
        folded.push(character);
        length += character.len_utf8();
    }
    folded
}

/// The day of a date for the calendar of the pages.
pub(crate) fn day_after(day: &DateTimeImmutable) -> Result<String, Thrown> {
    Ok(modify(day, "+1 day")?.format(DAY))
}
