//! `EventSubscriber/TimesheetSaveSubscriber.php` and
//! `EventSubscriber/TimesheetCleanupSubscriber.php`: a record that changes also
//! changes the values of its day.

use kimai_rs::doctrine::entity::{id_of, text};
use kimai_rs::plugin::{Event, Kind, Moment};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeZone;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::{Key, Object, Thrown, Value};

use crate::domain::units::key;
use crate::film::Film;
use crate::model::Engagement;
use crate::pending::{keep, take};

pub(crate) fn changed(event: &Event<'_>) -> Result<(), Thrown> {
    if event.kind != Kind::Timesheet {
        return Ok(());
    }
    let film = Film::new(event.database);
    match event.moment {
        Moment::CreatePost | Moment::UpdatePost => event
            .records
            .iter()
            .try_for_each(|record| saved(&film, record)),
        Moment::UpdatePre => {
            for record in event.records {
                if let Some(before) = stored(&film, event, record)? {
                    keep(record, |waiting| waiting.before = Some(before));
                }
            }
            Ok(())
        }
        Moment::Delete | Moment::DeleteMultiple => clean_up(&film, event.records),
        _ => Ok(()),
    }
}

/// `onUpdating($event)`: the engagement and the day of the stored record.
fn stored(
    film: &Film<'_>,
    event: &Event<'_>,
    record: &Object,
) -> Result<Option<(Engagement, String)>, Thrown> {
    let unit_of_work = event.database.manager()?.get_unit_of_work();
    let data = unit_of_work.get_original_entity_data(record);
    let value = |name: &str| data.get(&Key::from(name));
    let (Some(Value::Object(user)), Some(Value::Object(project)), Some(begin), Some(zone)) = (
        value("user"),
        value("project"),
        value("begin").and_then(date_of),
        value("timezone").and_then(text),
    ) else {
        return Ok(None);
    };
    let (Some(user), Some(project)) = (id_of(user)?, id_of(project)?) else {
        return Ok(None);
    };
    let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
    let day = key(&begin.set_timezone(&zone));
    let engagement = film.store.active(user, project, &day)?;
    Ok(engagement.map(|engagement| (engagement, day)))
}

/// `onSaved($event)`.
fn saved(film: &Film<'_>, record: &Object) -> Result<(), Thrown> {
    let waiting = take(record);
    let now = film
        .store
        .active_for(&Timesheet::from_object(record.clone()))?;
    if let (Some((engagement, day)), Some(patch)) = (&now, &waiting.patch) {
        film.patch(engagement, day, patch)?;
    }
    let Some((engagement, day)) = waiting.before else {
        return Ok(());
    };
    let is_same =
        now.is_some_and(|(other, other_day)| other.id == engagement.id && other_day == day);
    if is_same {
        return Ok(());
    }
    film.delete_orphan(&engagement, &day, &[])
}

/// `cleanUp($deleted)`.
fn clean_up(film: &Film<'_>, records: &[Object]) -> Result<(), Thrown> {
    let mut ids = Vec::new();
    let mut days: Vec<(Engagement, String)> = Vec::new();
    for record in records {
        ids.extend(id_of(record)?);
        let record = Timesheet::from_object(record.clone());
        if let Some((engagement, day)) = film.store.active_for(&record)? {
            let is_known = days
                .iter()
                .any(|(other, other_day)| other.id == engagement.id && *other_day == day);
            if !is_known {
                days.push((engagement, day));
            }
        }
    }
    days.iter()
        .try_for_each(|(engagement, day)| film.delete_orphan(engagement, day, &ids))
}
