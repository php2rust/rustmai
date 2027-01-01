//! `Service/DayNotes.php` and `Service/FilmDayService.php`: the note of a day,
//! which is the description of its records, and the other values of the day.

use std::collections::BTreeMap;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::TimesheetService;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use symfony_http_kernel::exception::Throwable;

use crate::domain::fields::{DayFields, Draft, read};
use crate::domain::note::{assign, clean, join};
use crate::domain::patch::Patch;
use crate::domain::units::{domain_error, key};
use crate::film::{Film, Range};
use crate::keeper;
use crate::lock::is_locked;
use crate::model::{Engagement, Entry};
use crate::store::Entries;

/// Who writes: the services of the request and its `TimesheetService`.
#[derive(Clone, Copy)]
pub(crate) struct Writer<'a> {
    pub(crate) services: &'a Services,
    pub(crate) records: &'a TimesheetService,
}

fn descriptions(entries: &[Entry]) -> Vec<String> {
    let entries = entries.iter();
    entries.map(|entry| entry.description.clone()).collect()
}

impl Film<'_> {
    /// `entries($engagement, $from, $to)`: the records that count, by their
    /// days.
    fn entries(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<BTreeMap<String, Vec<Entry>>, Thrown> {
        let (from, to) = (modify(range.0, "-1 day")?, modify(range.1, "+1 day")?);
        let (first, end) = (key(range.0), key(range.1));
        let mut days: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
        let entries = self.store.entries(engagement, &from, &to, Entries::All)?;
        for entry in entries {
            let day = entry.day();
            if entry.counts(engagement) && day >= first && day < end {
                days.entry(day).or_default().push(entry);
            }
        }
        Ok(days)
    }

    /// The records of one day.
    fn entries_of(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<Vec<Entry>, Thrown> {
        let next = modify(date, "+1 day")?;
        let mut days = self.entries(engagement, (date, &next))?;
        Ok(days.remove(&key(date)).unwrap_or_default())
    }

    /// `byDate($engagement, $from, $to)`.
    pub(crate) fn notes(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<BTreeMap<String, String>, Thrown> {
        let days = self.entries(engagement, range)?.into_iter();
        let notes = days.filter_map(|(day, entries)| {
            let descriptions = entries.iter().map(|entry| entry.description.as_str());
            Some((day, join(descriptions)?))
        });
        Ok(notes.collect())
    }

    /// `read($engagement, $date)`.
    pub(crate) fn note(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<Option<String>, Thrown> {
        let next = modify(date, "+1 day")?;
        Ok(self.notes(engagement, (date, &next))?.remove(&key(date)))
    }

    fn record(&self, entry: &Entry) -> Result<Timesheet, Thrown> {
        let record = self.store.entity(TIMESHEET, entry.id)?;
        let record = record.ok_or_else(|| domain_error("A record does not exist anymore."))?;
        Ok(Timesheet::from_object(record))
    }

    /// `locked($entries)`.
    fn has_locked(&self, services: &Services, entries: &[Entry]) -> Result<bool, Throwable> {
        for entry in entries {
            if is_locked(services, &self.record(entry).map_err(throwable)?)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `write($engagement, $date, $note)`: it is false if a record is locked.
    pub(crate) fn write_note(
        &self,
        writer: Writer<'_>,
        engagement: &Engagement,
        date: &DateTimeImmutable,
        note: Option<&str>,
    ) -> Result<bool, Throwable> {
        let entries = self.entries_of(engagement, date).map_err(throwable)?;
        if entries.is_empty() {
            return Ok(clean(note).is_none());
        }
        let Some(assigned) = assign(&descriptions(&entries), note) else {
            return Ok(true);
        };
        if self.has_locked(writer.services, &entries)? {
            return Ok(false);
        }
        for (entry, new) in entries.iter().zip(assigned) {
            if entry.description == new.as_deref().unwrap_or_default() {
                continue;
            }
            let record = self.record(entry).map_err(throwable)?;
            record.set_description(new.as_deref()).map_err(throwable)?;
            let saved = keeper::during(&record, || writer.records.save(&record));
            saved.map_err(|error| throwable(domain_error(error.message())))?;
        }
        Ok(true)
    }

    /// `refuses($engagement, $date, $note)`.
    pub(crate) fn refuses_note(
        &self,
        services: &Services,
        engagement: &Engagement,
        date: &DateTimeImmutable,
        note: Option<&str>,
    ) -> Result<bool, Throwable> {
        let entries = self.entries_of(engagement, date).map_err(throwable)?;
        Ok(assign(&descriptions(&entries), note).is_some()
            && self.has_locked(services, &entries)?)
    }

    /// `lockedDates($engagement, $from, $to)`.
    pub(crate) fn locked_days(
        &self,
        services: &Services,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<Vec<String>, Throwable> {
        let mut locked = Vec::new();
        for (day, entries) in self.entries(engagement, range).map_err(throwable)? {
            if self.has_locked(services, &entries)? {
                locked.push(day);
            }
        }
        Ok(locked)
    }

    /// The stored values of a day, or those of a new one.
    fn fields(&self, engagement: &Engagement, day: &str) -> Result<DayFields, Thrown> {
        let stored = self.store.film_day(engagement.id, day)?;
        let new = || DayFields::new(engagement.has_default_catering);
        Ok(stored.map_or_else(new, |stored| stored.fields))
    }

    /// `draft($engagement, $date, $fields)`.
    pub(crate) fn draft(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
        sent: &PhpArray,
    ) -> Result<Draft, Thrown> {
        let fields = self.fields(engagement, &key(date))?;
        Ok(read(sent, fields, self.note(engagement, date)?))
    }

    /// `patch($engagement, $date, $patch)`, without the note.
    pub(crate) fn patch(
        &self,
        engagement: &Engagement,
        day: &str,
        patch: &Patch,
    ) -> Result<DayFields, Thrown> {
        let mut fields = self.fields(engagement, day)?;
        patch.apply(&mut fields);
        self.store.save_film_day(engagement.id, day, &fields)?;
        Ok(fields)
    }

    /// `deleteIfOrphaned($engagement, $date, $excludedTimesheetIds)`.
    pub(crate) fn delete_orphan(
        &self,
        engagement: &Engagement,
        day: &str,
        excluded: &[i64],
    ) -> Result<(), Thrown> {
        let Some(stored) = self.store.film_day(engagement.id, day)? else {
            return Ok(());
        };
        let date = engagement.day(day)?;
        let (from, to) = (modify(&date, "-1 day")?, modify(&date, "+2 days")?);
        let entries = self
            .store
            .entries(engagement, &from, &to, Entries::Closed)?;
        let keeps = |entry: &Entry| {
            engagement.has_activity(entry.activity)
                && entry.day() == day
                && !excluded.contains(&entry.id)
        };
        if entries.iter().any(keeps) {
            return Ok(());
        }
        self.store.delete_film_day(stored.id)
    }
}
