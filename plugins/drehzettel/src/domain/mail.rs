//! `Domain/MailSchedule.php` and `Domain/MailTemplate.php`.

use std::collections::BTreeMap;

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::Thrown;

use super::names::MailRhythm;
use super::period::Period;
use super::units::number;

/// The last hour of a day.
pub(crate) const MAX_HOUR: i64 = 23;
pub(crate) const MAX_SUBJECT_LENGTH: usize = 255;
pub(crate) const MAX_BODY_LENGTH: usize = 5000;
pub(crate) const PLACEHOLDERS: [&str; 10] = [
    "name", "project", "customer", "role", "period", "from", "to", "week", "month", "year",
];

/// `MailSchedule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MailSchedule {
    pub(crate) rhythm: MailRhythm,
    /// From 1 for Monday to 7.
    pub(crate) weekday: i64,
    pub(crate) hour: i64,
}

impl Default for MailSchedule {
    fn default() -> Self {
        Self {
            rhythm: MailRhythm::Off,
            weekday: 1,
            hour: 7,
        }
    }
}

fn at(date: &DateTimeImmutable, hour: i64) -> Result<DateTimeImmutable, Thrown> {
    date.set_time(hour, 0, 0, 0).map_err(|error| thrown(&error))
}

impl MailSchedule {
    /// `lastSlot($now)`: the last time when a mail was due.
    pub(crate) fn last_slot(
        &self,
        now: &DateTimeImmutable,
    ) -> Result<Option<DateTimeImmutable>, Thrown> {
        let slot = match self.rhythm {
            MailRhythm::Off => return Ok(None),
            MailRhythm::Weekly => {
                let (year, week) = (number(now, "o"), number(now, "W"));
                let day = now.set_iso_date(year, week, self.weekday);
                let slot = at(&day.map_err(|error| thrown(&error))?, self.hour)?;
                if slot > *now {
                    modify(&slot, "-7 days")?
                } else {
                    slot
                }
            }
            MailRhythm::Monthly => {
                let slot = at(&modify(now, "first day of this month")?, self.hour)?;
                if slot > *now {
                    at(&modify(&slot, "first day of previous month")?, self.hour)?
                } else {
                    slot
                }
            }
        };
        Ok(Some(slot))
    }

    /// `nextSlot($now)`.
    pub(crate) fn next_slot(
        &self,
        now: &DateTimeImmutable,
    ) -> Result<Option<DateTimeImmutable>, Thrown> {
        let Some(last) = self.last_slot(now)? else {
            return Ok(None);
        };
        let modifier = if self.rhythm == MailRhythm::Monthly {
            "first day of next month"
        } else {
            "+7 days"
        };
        at(&modify(&last, modifier)?, self.hour).map(Some)
    }

    /// `period($slot)`: the days before the mail.
    pub(crate) fn period(&self, slot: &DateTimeImmutable) -> Result<Period, Thrown> {
        let day = modify(slot, "-1 day")?;
        let zone = day.get_timezone();
        if self.rhythm == MailRhythm::Monthly {
            return Period::month([number(&day, "Y"), number(&day, "n")], &zone);
        }
        Period::week([number(&day, "o"), number(&day, "W")], &zone)
    }
}

/// `MailTemplate`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MailTemplate {
    pub(crate) subject: String,
    pub(crate) body: String,
}

impl MailTemplate {
    /// `render($values)`.
    pub(crate) fn render(&self, values: &BTreeMap<&'static str, String>) -> Self {
        Self {
            subject: filled(&self.subject, values),
            body: filled(&self.body, values),
        }
    }
}

/// The text with the values of its placeholders. A value that looks like a
/// placeholder stays.
fn filled(text: &str, values: &BTreeMap<&'static str, String>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let (before, from) = rest.split_at(start);
        result.push_str(before);
        let found = PLACEHOLDERS.iter().find_map(|name| {
            let after = from.strip_prefix('{')?.strip_prefix(name)?;
            Some((*name, after.strip_prefix('}')?))
        });
        if let Some((name, after)) = found {
            result.push_str(values.get(name).map_or("", String::as_str));
            rest = after;
        } else {
            result.push('{');
            rest = from.get(1..).unwrap_or_default();
        }
    }
    result.push_str(rest);
    result
}

/// `placeholderList()`.
pub(crate) fn placeholder_list() -> String {
    PLACEHOLDERS.map(|name| format!("{{{name}}}")).join(", ")
}
