//! `src/Validator/Constraints/TimesheetMultiUpdate*.php`: the rules for the
//! values that many time records get.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use super::{RuleContext, violate};
use crate::doctrine::entity::{read, related};
use crate::form::multi_update::values;
use crate::security::teams;
use crate::security::timesheet::is_locked_at;
use crate::timesheet::record::Timesheet;

/// `TimesheetMultiUpdate`. The original has it on the class of the data; here
/// the form has it.
#[derive(Debug, Clone, PartialEq)]
pub struct TimesheetMultiUpdate {
    base: ConstraintBase,
}

impl TimesheetMultiUpdate {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\TimesheetMultiUpdate";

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

symfony_validator::constraint!(TimesheetMultiUpdate {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `TimesheetMultiUpdateValidator`.
pub(super) struct TimesheetMultiUpdateValidator(pub(super) Arc<RuleContext>);

/// Adds a violation to a field.
fn refuse(context: &mut ExecutionContext, field: &str, message: &str) -> Result<(), Error> {
    violate(context, field, message, PhpArray::new())
}

/// The entity that the user selected in a field.
fn selected<'a>(data: &'a PhpArray, name: &str) -> Option<&'a Object> {
    match data.get(&Key::from(name)) {
        Some(Value::Object(entity)) => Some(entity),
        _ => None,
    }
}

/// `validateActivityAndProject()`.
fn check_work(data: &PhpArray, context: &mut ExecutionContext) -> Result<(), Error> {
    let (activity, project) = (selected(data, "activity"), selected(data, "project"));
    let owner = activity.map(|activity| related(activity, "project"));
    let owner = owner.transpose()?.flatten();
    if owner.is_some() && project.is_none() {
        return refuse(context, "project", "Missing project.");
    }
    if activity.is_none() && project.is_some() {
        let message = "You need to choose an activity, if the project should be changed.";
        return refuse(context, "activity", message);
    }
    if let (Some(owner), Some(project)) = (&owner, project)
        && !Arc::ptr_eq(owner, project)
    {
        let message =
            "Project mismatch, project specific activity and timesheet project are different.";
        return refuse(context, "project", message);
    }
    if let Some(activity) = activity
        && !read(activity, "visible")?.is_truthy()
    {
        refuse(context, "activity", "Cannot assign a disabled activity.")?;
    }
    project.map_or(Ok(()), |project| check_project(data, project, context))
}

/// The part of `validateActivityAndProject()` for the project.
fn check_project(
    data: &PhpArray,
    project: &Object,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !read(project, "visible")?.is_truthy() {
        refuse(context, "project", "Cannot assign a disabled project.")?;
    }
    let customer = related(project, "customer")?;
    let is_visible = customer.map_or(Ok(Value::Null), |customer| read(&customer, "visible"))?;
    if !is_visible.is_truthy() {
        refuse(context, "customer", "Cannot assign a disabled customer.")?;
    }
    let Some(Value::Array(records)) = data.get(&Key::from("entities")) else {
        return Ok(());
    };
    for record in records.values().filter_map(Timesheet::of) {
        if is_locked_at(project, record.begin()?.as_ref())? {
            let message = "The project is locked for the selected times.";
            return refuse(context, "project", message);
        }
    }
    Ok(())
}

impl TimesheetMultiUpdateValidator {
    /// `validateTeamAccess()`: the select boxes offer each id that the browser
    /// sent, so they do not stop a user who sends one of another team.
    fn check_teams(&self, data: &PhpArray, context: &mut ExecutionContext) -> Result<(), Error> {
        let viewer = &self.0.viewer;
        if viewer.sees_all_data {
            return Ok(());
        }
        if let Some(project) = selected(data, "project")
            && !teams::check_project(viewer, project)?
        {
            let message = "You are not allowed to use this project.";
            refuse(context, "project", message)?;
        }
        if let Some(activity) = selected(data, "activity")
            && !teams::check_activity(viewer, activity)?
        {
            let message = "You are not allowed to use this activity.";
            refuse(context, "activity", message)?;
        }
        Ok(())
    }
}

impl ConstraintValidatorInterface for TimesheetMultiUpdateValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let data = &values(value);
        check_work(data, context)?;
        self.check_teams(data, context)?;
        let has = |name| {
            data.get(&Key::from(name))
                .is_some_and(|rate| !rate.is_null())
        };
        if has("fixedRate") && has("hourlyRate") {
            let message = "Cannot set hourly rate and fixed rate at the same time.";
            refuse(context, "fixedRate", message)?;
            refuse(context, "hourlyRate", message)?;
        }
        Ok(())
    }
}
