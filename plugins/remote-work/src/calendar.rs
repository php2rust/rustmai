//! `CalDav/IcalHelper.php`: the days as events of a calendar.

use kimai_rs::doctrine::entity::{id, read, read_text, related};
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entity::{date, is_home_office};
use crate::kind::{BUSINESS_TRIP, HOME_OFFICE};

/// The end of a line in a calendar.
const LINE_END: &str = "\r\n";
/// `Ymd`.
const DAY: &str = "Ymd";
/// Another version of an event has a larger number after ten seconds.
const SECONDS_PER_VERSION: i64 = 10;

/// `escapeText($text)`.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\\' | ';' | ',' => escaped.extend(['\\', letter]),
            '\n' => escaped.push_str("\\n"),
            '\r' => {}
            _ => escaped.push(letter),
        }
    }
    escaped
}

/// `Uid` without its domain, which is also the name of the file of an event.
pub(crate) fn name_of(work: &Object) -> Result<Option<String>, Thrown> {
    let (Some(user), Some(date)) = (related(work, "user")?, date(work)?) else {
        return Ok(None);
    };
    let (user, day, kind) = (id(&user)?, date.format(DAY), read_text(work, "type")?);
    Ok(Some(format!("remote-work-{user}-{day}-{kind}")))
}

/// `IcalHelper` for one answer.
pub(crate) struct Calendar {
    texts: RequestTranslator,
    domain: String,
    now: DateTimeImmutable,
}

impl Calendar {
    pub(crate) fn new(locale: String, domain: String) -> Self {
        Self {
            texts: RequestTranslator::new(locale),
            domain,
            now: DateTimeImmutable::now(),
        }
    }

    fn text(&self, id: &str) -> Result<String, Thrown> {
        let text = self
            .texts
            .trans(Some(id.as_bytes()), &PhpArray::new(), None, None);
        text.map(|text| text.to_string_lossy().into_owned())
            .map_err(|error| Thrown::new("RuntimeException", error.to_string().as_str(), 0))
    }

    /// `generateSummary($entry, true)`.
    fn summary(&self, work: &Object, comment: &str) -> Result<String, Thrown> {
        let kind = if is_home_office(work)? {
            HOME_OFFICE
        } else {
            BUSINESS_TRIP
        };
        let mut summary = self.text(kind)?;
        if read(work, "halfDay")?.is_truthy() {
            summary = format!("{summary} ({})", self.text("day_half")?);
        }
        if !comment.is_empty() {
            summary = format!("{summary}: {comment}");
        }
        Ok(summary)
    }

    /// `generateEvent(…)`, or nothing for a day without a date.
    fn add_event(&self, lines: &mut Vec<String>, work: &Object) -> Result<(), Thrown> {
        let (Some(name), Some(date)) = (name_of(work)?, date(work)?) else {
            return Ok(());
        };
        let next = kimai_rs::date_time_factory::modify(&date, "+1 day")?;
        let comment = read_text(work, "comment")?;
        lines.extend([
            "BEGIN:VEVENT".to_owned(),
            format!("UID:{name}@{}", self.domain),
            format!("DTSTAMP:{}", self.now.format("Ymd\\THis\\Z")),
            format!("DTSTART;VALUE=DATE:{}", date.format(DAY)),
            format!("DTEND;VALUE=DATE:{}", next.format(DAY)),
            format!("SUMMARY:{}", escape(&self.summary(work, &comment)?)),
            format!(
                "SEQUENCE:{}",
                self.now.get_timestamp() / SECONDS_PER_VERSION
            ),
            "TRANSP:OPAQUE".to_owned(),
        ]);
        if !comment.is_empty() {
            lines.push(format!("DESCRIPTION:{}", escape(&comment)));
        }
        lines.push("END:VEVENT".to_owned());
        Ok(())
    }

    fn calendar(&self, title: Option<String>, entries: &[Object]) -> Result<String, Thrown> {
        let mut lines: Vec<_> = [
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "PRODID:-//Kimai//RemoteWorkBundle//EN",
            "CALSCALE:GREGORIAN",
            "METHOD:PUBLISH",
        ]
        .map(str::to_owned)
        .into();
        lines.extend(title);
        for work in entries {
            self.add_event(&mut lines, work)?;
        }
        lines.push("END:VCALENDAR".to_owned());
        Ok(lines.join(LINE_END))
    }

    /// `generateCalendar($entries, $user, $domain)`.
    pub(crate) fn of_user(&self, user: &str, entries: &[Object]) -> Result<String, Thrown> {
        let title = escape(&self.text("remote_work")?);
        let title = format!("X-WR-CALNAME:{title} - {}", escape(user));
        self.calendar(Some(title), entries)
    }

    /// `generateSingleEventCalendar($entry, $domain)`.
    pub(crate) fn of_event(&self, work: &Object) -> Result<String, Thrown> {
        self.calendar(None, std::slice::from_ref(work))
    }
}
