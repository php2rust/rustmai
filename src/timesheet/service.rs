//! `src/Timesheet/TimesheetService.php`: creates and changes time records.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_validator::constraint_violation_list::ConstraintViolationList;
use symfony_validator::validator::ValidatorInterface as _;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use super::TrackingMode;
use super::record::{BillableMode, Timesheet};
use crate::repository::timesheet::active_entries;
use crate::user::User;
use crate::validator::RuleContext;

/// Why a record is not saved.
#[derive(Debug)]
pub enum Error {
    /// `ValidationFailedException`.
    Invalid(ConstraintViolationList),
    /// `ValidationFailedException`: another record of the user runs, and it
    /// breaks a rule when it stops.
    CannotStop(ConstraintViolationList),
    /// `AccessDeniedException`.
    Denied(String),
    Other(Thrown),
}

impl From<Thrown> for Error {
    fn from(thrown: Thrown) -> Self {
        Self::Other(thrown)
    }
}

impl Error {
    /// `getMessage()`.
    pub fn message(&self) -> String {
        match self {
            Self::Invalid(_) => "Validation Failed".to_owned(),
            Self::CannotStop(_) => "Cannot stop running timesheet".to_owned(),
            Self::Denied(message) => message.clone(),
            Self::Other(thrown) => thrown.message.to_string_lossy().into_owned(),
        }
    }
}

/// `TimesheetService`.
pub struct TimesheetService {
    rules: Arc<RuleContext>,
    validator: Arc<RecursiveValidator>,
}

impl TimesheetService {
    /// The service with the rules for the user of a request.
    pub const fn new(rules: Arc<RuleContext>, validator: Arc<RecursiveValidator>) -> Self {
        Self { rules, validator }
    }

    fn manager(&self) -> Result<&Arc<EntityManager>, Thrown> {
        self.rules.database.manager()
    }

    /// `prepareNewTimesheet($timesheet, $request)`: gives a new record the
    /// times that the parameters of the URL have, or those of now.
    ///
    /// # Errors
    ///
    /// The settings are not valid.
    pub fn prepare(&self, record: &Timesheet, parameters: &PhpArray) -> Result<(), Thrown> {
        let mode = TrackingMode::active(&self.rules.configuration)?;
        let owner = self.rules.owner(record)?;
        mode.create(&self.rules.configuration, record, &owner, parameters)?;
        record.set_billable_mode(BillableMode::Automatic)
    }

    /// `saveTimesheet($timesheet)`.
    ///
    /// # Errors
    ///
    /// A new record breaks a rule, the user has no permission for it, or the
    /// database does not take it.
    pub fn save(&self, record: &Timesheet) -> Result<(), Error> {
        if record.id()?.is_some() {
            return Ok(self.store(record)?);
        }
        let permission = if record.is_running()? {
            "start"
        } else {
            "create"
        };
        if !self.rules.is_granted(permission, &record.value())? {
            let message = format!("You are not allowed to {permission} this timesheet record");
            return Err(Error::Denied(message));
        }

        let manager = self.manager()?;
        run_now(manager.begin_transaction())?;
        let result = self.save_new(record);
        if result.is_err() {
            run_now(manager.rollback())?;
        }
        result
    }

    /// The part of `saveNewTimesheet()` in the transaction.
    fn save_new(&self, record: &Timesheet) -> Result<(), Error> {
        self.validate(record)?;
        self.store(record)?;
        if record.is_running()? {
            self.stop_others(record).map_err(|error| match error {
                Error::Invalid(violations) => Error::CannotStop(violations),
                error => error,
            })?;
        }
        Ok(run_now(self.manager()?.commit())?)
    }

    /// `validateTimesheet($timesheet)`.
    ///
    /// # Errors
    ///
    /// The record breaks a rule.
    pub fn validate(&self, record: &Timesheet) -> Result<(), Error> {
        let violations = self.validator.validate(&record.value(), None, None);
        let violations = violations.map_err(|error| error.to_thrown())?;
        if violations.is_empty() {
            return Ok(());
        }
        Err(Error::Invalid(violations))
    }

    /// Writes the record, which gets the time zone of its owner. Somebody
    /// else can have changed it.
    fn store(&self, record: &Timesheet) -> Result<(), Thrown> {
        let owner = self.rules.owner(record)?;
        if record.timezone()? != owner.timezone() {
            record.set_timezone(owner.timezone())?;
        }
        self.flush(record)
    }

    fn flush(&self, record: &Timesheet) -> Result<(), Thrown> {
        let manager = self.manager()?;
        manager.persist(record.object())?;
        run_now(manager.flush())
    }

    /// `stopTimesheet($timesheet)`. A record that has ended does not change:
    /// the user can have two windows.
    ///
    /// # Errors
    ///
    /// The record breaks a rule, or the database does not take it.
    pub fn stop(&self, record: &Timesheet) -> Result<(), Error> {
        if !end_now(record)? {
            return Ok(());
        }
        self.validate(record)?;
        Ok(self.flush(record)?)
    }

    /// `stopAll()`: ends the records of all users, and gives their number. No
    /// rule can refuse it.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn stop_all(&self) -> Result<usize, Thrown> {
        let records = active_entries(self.manager()?, None)?;
        for record in &records {
            let record = Timesheet::from_object(record.clone());
            if end_now(&record)? {
                self.flush(&record)?;
            }
        }
        Ok(records.len())
    }

    /// `deleteTimesheet($timesheet)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn delete(&self, record: &Timesheet) -> Result<(), Thrown> {
        let manager = self.manager()?;
        run_now(manager.remove(record.object()))?;
        run_now(manager.flush())
    }

    /// `validateTimesheet()` for each record, and [`Self::store_all`].
    ///
    /// # Errors
    ///
    /// A record breaks a rule, or the database does not take it.
    pub fn update_all(&self, records: &[Timesheet]) -> Result<(), Error> {
        for record in records {
            self.validate(record)?;
        }
        Ok(self.store_all(records)?)
    }

    /// `updateMultipleTimesheets($timesheets)`: writes all records or none.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn store_all(&self, records: &[Timesheet]) -> Result<(), Thrown> {
        self.in_transaction(|manager| {
            let mut records = records.iter();
            records.try_for_each(|record| manager.persist(record.object()))
        })
    }

    /// `deleteMultipleTimesheets($timesheets)`: deletes all records or none.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn delete_all(&self, records: &[Timesheet]) -> Result<(), Thrown> {
        self.in_transaction(|manager| {
            let mut records = records.iter();
            records.try_for_each(|record| run_now(manager.remove(record.object())))
        })
    }

    /// Changes the records and writes them in one transaction.
    fn in_transaction(
        &self,
        change: impl FnOnce(&EntityManager) -> Result<(), Thrown>,
    ) -> Result<(), Thrown> {
        let manager = self.manager()?;
        run_now(manager.begin_transaction())?;
        let result = change(manager)
            .and_then(|()| run_now(manager.flush()))
            .and_then(|()| run_now(manager.commit()));
        if result.is_err() {
            run_now(manager.rollback())?;
        }
        result
    }

    /// `stopActiveEntries($timesheet)`: stops the oldest records of the user
    /// when more run than the settings allow.
    fn stop_others(&self, record: &Timesheet) -> Result<(), Error> {
        let setting = "timesheet.active_entries.hard_limit";
        let limit = to_int(&self.rules.configuration.find(setting));
        let owner: User = self.rules.owner(record)?;
        let active = active_entries(self.manager()?, Some(owner.id()))?;
        let limit = usize::try_from(limit).unwrap_or(0);
        let mut surplus = active.len().saturating_sub(limit);
        for other in active.into_iter().rev().map(Timesheet::from_object) {
            if surplus > 0 && other.id()? != record.id()? {
                self.stop(&other)?;
                surplus -= 1;
            }
        }
        Ok(())
    }

    /// The rules of the service.
    pub const fn rules(&self) -> &Arc<RuleContext> {
        &self.rules
    }
}

/// Ends a record that runs. Gives `false` if it has already ended.
fn end_now(record: &Timesheet) -> Result<bool, Thrown> {
    let (Some(begin), None) = (record.begin()?, record.end()?) else {
        return Ok(false);
    };
    let now = DateTimeImmutable::now().set_timezone(&begin.get_timezone());
    record.set_begin(&begin)?;
    record.set_end(Some(&now))?;
    Ok(true)
}

/// `$value` as text, if the parameter is a text.
pub(super) fn parameter(parameters: &PhpArray, name: &str) -> Option<String> {
    match parameters.get(&name.into()) {
        Some(Value::String(text)) => Some(text.to_string_lossy().into_owned()),
        _ => None,
    }
}
