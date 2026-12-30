//! `src/Validator/Constraints/QuickEntry*.php`: the rules for the times of a
//! week.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::validator::Constraints;

use super::{TimesheetConstraint, timesheet, violate};
use crate::quick_entry::Row;
use crate::timesheet::record::Timesheet;

/// `QuickEntryModel`: a row with a duration needs a project and an activity.
#[derive(Debug, Clone, PartialEq)]
pub struct RowRules {
    base: ConstraintBase,
}

/// `QuickEntryTimesheet`: the rules for a time record, for the durations that
/// the user typed.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordRules {
    base: ConstraintBase,
}

impl RowRules {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\QuickEntryModel";

    #[expect(
        clippy::new_without_default,
        reason = "a constraint is made as in the original, with new"
    )]
    pub fn new() -> Self {
        Self {
            base: ConstraintBase::new(None, Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

impl RecordRules {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\QuickEntryTimesheet";

    #[expect(
        clippy::new_without_default,
        reason = "a constraint is made as in the original, with new"
    )]
    pub fn new() -> Self {
        Self {
            base: ConstraintBase::new(None, Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(RowRules {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

symfony_validator::constraint!(RecordRules {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `QuickEntryModelValidator`.
pub(super) struct RowValidator;

impl ConstraintValidatorInterface for RowValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(row) = Row::of(value).filter(|row| !row.is_prototype()) else {
            return Ok(());
        };
        if !row.has_existing_record()? && row.new_records()?.is_empty() {
            return Ok(());
        }
        if row.activity().is_none() {
            let message = "An activity needs to be selected.";
            violate(context, "activity", message, PhpArray::new())?;
        }
        if row.project().is_none() {
            let message = "A project needs to be selected.";
            violate(context, "project", message, PhpArray::new())?;
        }
        Ok(())
    }
}

/// `QuickEntryTimesheetValidator`.
pub(super) struct RecordValidator;

impl ConstraintValidatorInterface for RecordValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(record) = Timesheet::of(value) else {
            return Ok(());
        };
        if record.id()?.is_none() && record.stored_duration()?.is_none() {
            return Ok(());
        }
        let validator = context.get_validator();
        let mut validator = validator.in_context(context);
        validator.at_path("duration")?;
        let rules: Arc<dyn Constraint> = TimesheetConstraint::new(timesheet::Scope::All);
        validator.validate(value, Some(Constraints::from(vec![rules])), None)
    }
}
