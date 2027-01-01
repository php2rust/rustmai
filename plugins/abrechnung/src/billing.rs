//! `Service/BillingService.php`, `Service/BillingAction.php` and
//! `Service/BillingResult.php`: the only place that changes the state of the
//! records.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::TimesheetService;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

use crate::items::{lacks_amount, list};
use crate::undo::Entry;
use crate::{Texts, keeper};

/// What the user does with the records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Mark,
    Unmark,
}

impl Action {
    /// `tryFrom($value)`.
    pub(crate) fn of(name: &str) -> Option<Self> {
        match name {
            "mark" => Some(Self::Mark),
            "unmark" => Some(Self::Unmark),
            _ => None,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Mark => "mark",
            Self::Unmark => "unmark",
        }
    }

    const fn is_exported(self) -> bool {
        matches!(self, Self::Mark)
    }

    const fn reverse(self) -> Self {
        match self {
            Self::Mark => Self::Unmark,
            Self::Unmark => Self::Mark,
        }
    }
}

/// What happened to each record.
#[derive(Default)]
pub(crate) struct Outcome {
    /// The records that have the wanted state now.
    states: PhpArray,
    /// Those that got it now, with the time of the change.
    pub(crate) changed: Vec<(i64, Option<i64>)>,
    /// Not permitted, or changed since the action that the user takes back.
    skipped: Vec<i64>,
    /// The database did not take them.
    failed: Vec<i64>,
    pub(crate) message: String,
}

impl Outcome {
    pub(crate) const fn is_complete(&self) -> bool {
        self.skipped.is_empty() && self.failed.is_empty()
    }

    pub(crate) fn changed_ids(&self) -> PhpArray {
        PhpArray::list(self.changed.iter().map(|(id, _)| Value::from(*id)))
    }

    /// The answer for a script.
    pub(crate) fn json(&self) -> PhpArray {
        php_array![
            "success" => self.is_complete(),
            // An empty one is a list, as the serializer of Symfony writes it.
            "states" => self.states.clone(),
            "changed" => self.changed_ids(),
            "skipped" => list(&self.skipped),
            "failed" => list(&self.failed),
            "message" => self.message.as_str(),
        ]
    }
}

fn number(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// `getModifiedAt()?->getTimestamp()`.
fn modified(record: &Timesheet) -> Result<Option<i64>, Thrown> {
    let modified = read(record.object(), "modifiedAt")?;
    Ok(date_of(&modified).map(|date| date.get_timestamp()))
}

/// `findByIds($ids)`: without any check of a permission.
fn find(database: &RequestDatabase, ids: &[i64]) -> Result<Vec<(i64, Timesheet)>, Thrown> {
    let repository = database.manager()?.get_repository(TIMESHEET)?;
    let criteria = php_array!["id" => list(ids)];
    let records = run_now(repository.find_by(&criteria, None, None, None))?;
    let records = records.into_iter().map(Timesheet::from_object);
    records
        .map(|record| Ok((id(record.object())?, record)))
        .collect()
}

/// `isExported($id)`: the stored state, whatever a loaded record says.
fn stored_state(database: &RequestDatabase, id: i64) -> Result<Option<bool>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["t.exported".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["t.id = :id".into()])?
        .set_parameter("id", Value::from(id), None);
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let row = rows.as_array().and_then(|rows| rows.values().next());
    let state = row.and_then(Value::as_array);
    let state = state.and_then(|row| row.get(&Key::from("exported")));
    Ok(state.map(Value::is_truthy))
}

/// `BillingService` of a request.
pub(crate) struct Billing<'a> {
    pub(crate) services: &'a Services,
    pub(crate) timesheets: TimesheetService,
    pub(crate) texts: &'a Texts,
}

impl Billing<'_> {
    /// `apply($ids, $action)`: sets the state, and never toggles it. Only a
    /// user with `edit_exported_timesheet` opens a billed record again.
    pub(crate) fn apply(&self, ids: &[i64], action: Action) -> Result<Outcome, Throwable> {
        let may_open =
            action == Action::Mark || self.services.is_granted("edit_exported_timesheet")?;
        self.change(ids, action, "abrechnung.result.skipped", |record| {
            Ok(may_open || !record.is_exported()?)
        })
    }

    /// `undo($entry, $ids)`: takes back the own action, but only for records
    /// that did not change after it.
    pub(crate) fn undo(&self, entry: &Entry, ids: &[i64]) -> Result<Outcome, Throwable> {
        let action = entry.action.reverse();
        self.change(ids, action, "abrechnung.result.conflict", |record| {
            let id = record.id()?;
            let mut changed = entry.changed.iter();
            let changed = changed.find(|(changed, _)| Some(*changed) == id);
            let known = changed.and_then(|(_, time)| *time);
            Ok(record.is_exported()? != action.is_exported() && modified(record)? == known)
        })
    }

    /// `change()`.
    fn change(
        &self,
        ids: &[i64],
        action: Action,
        skipped: &str,
        is_allowed: impl Fn(&Timesheet) -> Result<bool, Thrown>,
    ) -> Result<Outcome, Throwable> {
        let wanted = action.is_exported();
        let mut outcome = Outcome::default();
        let mut without_amount = 0_i64;
        let records = find(&self.services.database, ids).map_err(throwable)?;
        for id in ids {
            let record = records.iter().find(|(known, _)| known == id);
            let Some((_, record)) = record else {
                outcome.skipped.push(*id);
                continue;
            };
            let is_granted = self
                .services
                .is_granted_on("edit_export", &record.value())?;
            if !is_granted || !is_allowed(record).map_err(throwable)? {
                outcome.skipped.push(*id);
                continue;
            }
            if record.is_exported().map_err(throwable)? != wanted {
                if !self.save(*id, record, action).map_err(throwable)? {
                    outcome.failed.push(*id);
                    continue;
                }
                let time = modified(record).map_err(throwable)?;
                outcome.changed.push((*id, time));
                if wanted && lacks_amount(self.services, record)? {
                    without_amount += 1;
                }
            }
            outcome.states.insert(*id, wanted.into());
        }
        let result = if wanted { "marked" } else { "unmarked" };
        let result = format!("abrechnung.result.{result}");
        let message = self.describe([
            (&result, number(outcome.changed.len())),
            ("abrechnung.result.no_amount", without_amount),
            (skipped, number(outcome.skipped.len())),
            ("abrechnung.result.failed", number(outcome.failed.len())),
        ]);
        outcome.message = message.map_err(throwable)?;
        Ok(outcome)
    }

    /// `save($timesheet, $action)`: another plugin can report an error after
    /// the record is stored, so the database decides then.
    fn save(&self, id: i64, record: &Timesheet, action: Action) -> Result<bool, Thrown> {
        let save = || {
            record.set_exported(action.is_exported())?;
            keeper::during(record, || self.timesheets.save(record))
        };
        let Err(error) = save() else {
            return Ok(true);
        };
        tracing::error!("{}", error.message());
        let database = &self.services.database;
        if stored_state(database, id)? == Some(action.is_exported()) {
            return Ok(true);
        }
        database.manager()?.detach(record.object())?;
        Ok(false)
    }

    /// `describe($counts)`, such as `3 entries marked as billed · 1 entry
    /// skipped: no permission`.
    fn describe(&self, counts: [(&str, i64); 4]) -> Result<String, Thrown> {
        let counts = counts.into_iter().filter(|(_, count)| *count > 0);
        let texts = counts.map(|(name, count)| self.texts.with(name, [("%count%", count.into())]));
        let texts = texts.collect::<Result<Vec<_>, _>>()?;
        if texts.is_empty() {
            self.texts.text("abrechnung.result.unchanged")
        } else {
            Ok(texts.join(" · "))
        }
    }
}
