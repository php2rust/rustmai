//! `Timesheet/` and `Validator/`: rules, times and amounts of records.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::read_text;
use kimai_rs::timesheet::PluginMode;
use kimai_rs::timesheet::calculators::{Calculation, RecordCalculator};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::rounding::{Part, RoundingMode};
use kimai_rs::user::User;
use kimai_rs::validator::violate;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

/// The seconds of the break at noon.
const LUNCH: i64 = 1800;

/// Work with `[extra]` in its description costs 10 more.
pub(crate) struct Extra;

impl RecordCalculator for Extra {
    fn calculate(
        &self,
        _: &Calculation<'_>,
        record: &Timesheet,
        _: &PhpArray,
    ) -> Result<(), Thrown> {
        if record.description()?.contains("[extra]") {
            record.set_rate(record.rate()? + 10.0)?;
        }
        Ok(())
    }
}

/// A new record of work with `[lunch]` in its description has a break of half
/// an hour. This is before the calculation of the duration.
pub(crate) struct Pause;

impl RecordCalculator for Pause {
    fn calculate(
        &self,
        _: &Calculation<'_>,
        record: &Timesheet,
        changes: &PhpArray,
    ) -> Result<(), Thrown> {
        if changes.is_empty() && record.description()?.contains("[lunch]") {
            record.set_pause(LUNCH)?;
        }
        Ok(())
    }

    fn priority(&self) -> i64 {
        150
    }
}

/// Makes each record shorter.
pub(crate) struct Short;

impl RoundingMode for Short {
    fn id(&self) -> &'static str {
        "short"
    }

    fn round(&self, part: Part, seconds: i64, step: i64) -> i64 {
        if step <= 0 {
            return seconds;
        }
        let earlier = seconds - seconds.rem_euclid(step);
        if part == Part::Begin && earlier < seconds {
            earlier + step
        } else {
            earlier
        }
    }
}

/// A new record begins at half past seven. The user gives its duration.
pub(crate) struct Morning;

impl PluginMode for Morning {
    fn id(&self) -> &'static str {
        "morning"
    }

    fn create(
        &self,
        _: &SystemConfiguration,
        record: &Timesheet,
        user: &User,
        _: &PhpArray,
    ) -> Result<(), Thrown> {
        if record.begin()?.is_some() {
            return Ok(());
        }
        let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
        let today = DateTimeImmutable::now().set_timezone(&zone);
        let begin = today.set_time(7, 30, 0, 0);
        record.set_begin(&begin.map_err(|error| thrown(&error))?)
    }

    fn can_edit_begin(&self) -> bool {
        true
    }

    fn can_edit_end(&self) -> bool {
        false
    }

    fn can_edit_duration(&self) -> bool {
        true
    }

    fn can_update_times_with_api(&self) -> bool {
        true
    }

    fn shows_begin_and_end(&self) -> bool {
        false
    }
}

/// Nobody can write about secret work.
pub(crate) fn check(record: &Timesheet, context: &mut ExecutionContext) -> Result<(), Error> {
    if record.description()?.contains("[secret]") {
        let message = "This work is a secret.";
        violate(context, "description", message, PhpArray::new())?;
    }
    Ok(())
}

/// Nobody can make a secret project.
pub(crate) fn check_project(project: &Object, context: &mut ExecutionContext) -> Result<(), Error> {
    if read_text(project, "name")?.contains("Secret") {
        let message = "This project is a secret.";
        violate(context, "name", message, PhpArray::new())?;
    }
    Ok(())
}
