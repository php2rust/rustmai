//! `Service/AbsenceTimesheetService.php`: a time record for each day of an
//! absence that counts as work.

use std::collections::{HashMap, HashSet};

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, TIMESHEET, TIMESHEET_META, USER};
use kimai_rs::own_field;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

use crate::contract::Contract;
use crate::model::{Absence, DAY, Kind, local_date};
use crate::settings::{Mode, Settings};
use crate::store::Store;

/// The field of a record with the id of its absence.
pub(crate) const FIELD: &str = "holiday_absence_id";
/// The hour at which the work begins.
const BEGIN: &str = "09:00:00";

/// The seconds of the generated records, by the absences and the days.
pub(crate) type Generated = HashMap<i64, HashMap<String, i64>>;

/// A record that belongs to an absence.
struct Found {
    record: i64,
    absence: i64,
    day: String,
    duration: i64,
    is_exported: bool,
}

/// The absence in the text of an old record: `Absence (#12)`.
fn absence_in(description: &str) -> Option<i64> {
    let id = description.strip_prefix("Absence (#")?.strip_suffix(')')?;
    let is_number = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| id.parse().ok()).flatten()
}

/// The generated records of the plugin.
pub(crate) struct Records<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) settings: &'a Settings,
}

impl Records<'_> {
    /// `findAbsenceTimesheets()`. A record without the field is an old one.
    fn find(&self, condition: &str, values: &PhpArray) -> Result<Vec<Found>, Thrown> {
        let (project, activity) = self.settings.project_and_activity().unwrap_or((0, 0));
        let sql = format!(
            "SELECT t.id, t.exported, t.duration, t.description, m.value AS absence, \
             DATE(t.date_tz) AS day FROM kimai2_timesheet t \
             LEFT JOIN kimai2_timesheet_meta m ON m.timesheet_id = t.id AND m.name = ? \
             WHERE (m.id IS NOT NULL OR (t.project_id = ? AND t.activity_id = ? \
             AND t.description LIKE 'Absence (#%)')) AND {condition} ORDER BY t.id"
        );
        let first = [FIELD.into(), project.into(), activity.into()];
        let values = PhpArray::list(first.into_iter().chain(values.values().cloned()));
        let rows = self.database.rows(&sql, &values)?;
        let found = rows.iter().filter_map(|row| {
            let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
            let absence = match text(&field("absence")).filter(|id| !id.is_empty()) {
                Some(id) => to_int(&id.into()),
                None => absence_in(&text(&field("description"))?)?,
            };
            Some(Found {
                record: to_int(&field("id")),
                absence,
                day: text(&field("day"))?,
                duration: to_int(&field("duration")),
                is_exported: field("exported").is_truthy(),
            })
        });
        Ok(found.collect())
    }

    /// `getAbsenceTimesheetDays($user, $from, $to)`.
    pub(crate) fn generated(&self, user: i64, from: &str, to: &str) -> Result<Generated, Thrown> {
        let condition = "t.user = ? AND t.date_tz BETWEEN ? AND ?";
        let mut generated = Generated::new();
        for found in self.find(condition, &php_array![user, from, to])? {
            let days = generated.entry(found.absence).or_default();
            *days.entry(found.day).or_default() += found.duration;
        }
        Ok(generated)
    }

    fn entity(&self, class: &str, id: i64) -> Result<Option<Object>, Thrown> {
        run_now(self.database.manager()?.find(class, Value::Int(id)))
    }

    /// `removeAbsenceTimesheets($absence)`: the result has the days with an
    /// exported record, which stays.
    pub(crate) fn remove(&self, absence: &Absence) -> Result<HashSet<String>, Thrown> {
        let mut kept = HashSet::new();
        let Some(id) = absence.id else {
            return Ok(kept);
        };
        for found in self.find("t.user = ?", &php_array![absence.user])? {
            if found.absence != id {
                continue;
            }
            if found.is_exported {
                kept.insert(found.day);
            } else if let Some(record) = self.entity(TIMESHEET, found.record)? {
                self.database.remove(&record)?;
            }
        }
        Ok(kept)
    }

    /// `syncAbsence($absence)`: writes the records of an approved absence.
    pub(crate) fn sync(&self, absence: &Absence, contract: &Contract<'_>) -> Result<(), Thrown> {
        let Some((project, activity)) = self.settings.project_and_activity() else {
            return Ok(());
        };
        if self.settings.mode(absence.kind) != Mode::Compensate || absence.kind == Kind::TimeOff {
            return Ok(());
        }
        let (Some(project), Some(activity), Some(user), Some(id)) = (
            self.entity(PROJECT, project)?,
            self.entity(ACTIVITY, activity)?,
            self.entity(USER, absence.user)?,
            absence.id,
        ) else {
            return Ok(());
        };
        let kept = self.remove(absence)?;
        let worked = Store(self.database).worked(absence.user, &absence.start, &absence.end)?;
        for day in absence.days()? {
            let name = day.format(DAY);
            if kept.contains(&name) || !contract.is_workday(&day)? {
                continue;
            }
            let worked = worked.get(&name).copied().unwrap_or_default();
            let duration = contract.absence_seconds(absence, &day, worked)?;
            if duration <= 0 {
                continue;
            }
            let begin = local_date(&format!("{name} {BEGIN}"))?;
            let record = Timesheet::new(&user)?;
            record.set_project(&project)?;
            record.set_activity(&activity)?;
            record.set_begin(&begin)?;
            let end = begin.set_timestamp(begin.get_timestamp() + duration);
            record.set_end(Some(&end))?;
            record.set_duration(Some(duration))?;
            record.set_description(Some(&format!("Absence (#{id})")))?;
            record.set_billable_mode(BillableMode::No)?;
            record.set_billable(false)?;
            let field = construct(TIMESHEET_META, &[])?;
            write(&field, "name", FIELD.into())?;
            own_field::set_field(record.object(), &field)?;
            own_field::set_value(&field, id.to_string().into())?;
            write(&field, "visible", false.into())?;
            self.database.store(record.object())?;
        }
        Ok(())
    }
}
