//! `src/Doctrine/TimesheetSubscriber.php`, `src/Doctrine/ModifiedSubscriber.php`
//! and `src/Timesheet/Calculator/*.php`: the values that a record gets just
//! before it is stored.

use std::any::Any;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown};
use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::event::ManagerEventArgs;

use super::money::RateCalculator;
use super::rates;
use super::record::{BillableMode, Timesheet};
use super::rounding::Rounding;
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::{read, related};
use crate::doctrine::mapping::TIMESHEET;
use crate::plugin::plugins;

/// The changes after which the amounts are calculated again.
const SOURCES_OF_RATES: [&str; 3] = ["project", "activity", "user"];
/// The amounts. The amounts stay when the user changes one of them.
const RATES: [&str; 4] = ["hourlyRate", "fixedRate", "internalRate", "rate"];

/// `isBillable()` of an activity, a project or a customer. Without an entity,
/// nothing prevents that a customer pays.
fn is_billable(entity: Option<&Object>) -> Result<bool, Thrown> {
    entity.map_or(Ok(true), |entity| Ok(read(entity, "billable")?.is_truthy()))
}

/// `BillableCalculator`.
///
/// # Errors
///
/// The object is no record.
pub fn calculate_billable(record: &Timesheet) -> Result<(), Thrown> {
    match record.billable_mode()? {
        Some(BillableMode::No) => record.set_billable(false),
        Some(BillableMode::Yes) => record.set_billable(true),
        Some(BillableMode::Automatic) => {
            let project = record.project()?;
            let customer = match &project {
                Some(project) => related(project, "customer")?,
                None => None,
            };
            record.set_billable(
                is_billable(record.activity()?.as_ref())?
                    && is_billable(project.as_ref())?
                    && is_billable(customer.as_ref())?,
            )
        }
        Some(BillableMode::Default) | None => Ok(()),
    }
}

/// `RateResetCalculator`.
fn reset_rates(record: &Timesheet, changes: &PhpArray) -> Result<(), Thrown> {
    let has = |names: &[&str]| {
        names
            .iter()
            .any(|name| changes.contains_key(&Key::from(*name)))
    };
    if !has(&RATES) && has(&SOURCES_OF_RATES) {
        return record.reset_rates();
    }
    Ok(())
}

/// What a calculator can read.
#[derive(Clone, Copy)]
pub struct Calculation<'a> {
    pub connection: &'a Connection,
    /// The entity manager, which is about to store the record.
    pub manager: &'a dyn EntityManagerInterface,
    pub configuration: &'a SystemConfiguration,
}

/// `CalculatorInterface`: a plugin that changes a record just before the
/// database stores it.
pub trait RecordCalculator: Sync {
    /// `calculate($record, $changeset)`. The changes have the names of the
    /// properties, and are empty for a new record.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn calculate(
        &self,
        context: &Calculation<'_>,
        record: &Timesheet,
        changes: &PhpArray,
    ) -> Result<(), Thrown>;

    /// `getPriority()`: a higher one is later. See [`Step`] for those of the
    /// program.
    fn priority(&self) -> i64 {
        1000
    }
}

/// The calculators of the program with their priorities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    ResetRates = 50,
    Billable = 100,
    Duration = 200,
    Rate = 300,
}

/// The listener for `onFlush`.
pub struct TimesheetSubscriber {
    configuration: SystemConfiguration,
    rounding: Rounding,
    calculator: RateCalculator,
}

impl TimesheetSubscriber {
    /// The calculators of the settings.
    pub fn new(configuration: &SystemConfiguration) -> Self {
        Self {
            configuration: configuration.clone(),
            rounding: Rounding::new(configuration),
            calculator: RateCalculator::new(configuration),
        }
    }

    /// `calculateFields($entity, $changes)`.
    fn calculate(
        &self,
        manager: &dyn EntityManagerInterface,
        record: &Timesheet,
        changes: &PhpArray,
    ) -> Result<(), Thrown> {
        record.mark_as_modified()?;
        let added = plugins()
            .iter()
            .flat_map(|plugin| plugin.record_calculators());
        let mut added: Vec<_> = added.collect();
        added.sort_by_key(|calculator| calculator.priority());
        let mut added = added.into_iter().peekable();
        let connection = manager.get_connection();
        let context = Calculation {
            connection,
            manager,
            configuration: &self.configuration,
        };
        for step in [Step::ResetRates, Step::Billable, Step::Duration, Step::Rate] {
            while let Some(first) = added.next_if(|added| added.priority() < step as i64) {
                first.calculate(&context, record, changes)?;
            }
            match step {
                Step::ResetRates => reset_rates(record, changes)?,
                Step::Billable => calculate_billable(record)?,
                Step::Duration => self.calculate_duration(record)?,
                Step::Rate => self.calculate_rate(connection, record)?,
            }
        }
        added.try_for_each(|calculator| calculator.calculate(&context, record, changes))
    }

    /// `DurationCalculator`.
    fn calculate_duration(&self, record: &Timesheet) -> Result<(), Thrown> {
        if record.is_running()? {
            return Ok(());
        }
        record.set_duration(record.calculated_duration()?)?;
        self.rounding.apply(record)
    }

    /// `RateCalculator`.
    fn calculate_rate(&self, connection: &Connection, record: &Timesheet) -> Result<(), Thrown> {
        let rate = rates::calculate(connection, self.calculator, record)?;
        record.set_rate(rate.total)?;
        record.set_internal_rate(Some(rate.internal))?;
        if rate.hourly.is_some() {
            record.set_hourly_rate(rate.hourly)?;
        }
        if rate.fixed.is_some() {
            record.set_fixed_rate(rate.fixed)?;
        }
        Ok(())
    }
}

impl EventListener for TimesheetSubscriber {
    fn call(&self, _: &str, event: &dyn EventArgs) -> Result<(), ListenerError> {
        let Some(event) = (event as &dyn Any).downcast_ref::<ManagerEventArgs>() else {
            return Ok(());
        };
        let manager = event.get_object_manager();
        let unit_of_work = manager.get_unit_of_work();
        let updates = unit_of_work.get_scheduled_entity_updates();
        let changed = updates
            .into_iter()
            .map(|entity| (unit_of_work.get_entity_change_set(&entity), entity));
        let insertions = unit_of_work.get_scheduled_entity_insertions();
        let new = insertions
            .into_iter()
            .map(|entity| (PhpArray::new(), entity));
        for (changes, entity) in changed.chain(new) {
            if entity.class() != TIMESHEET {
                continue;
            }
            let record = Timesheet::from_object(entity);
            self.calculate(manager.as_ref(), &record, &changes)?;
            let metadata = manager.get_class_metadata(TIMESHEET)?;
            unit_of_work.recompute_single_entity_change_set(&metadata, record.object())?;
        }
        Ok(())
    }
}
