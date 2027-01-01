//! `Validator/Constraints/RemoteWork.php` and `RemoteWorkValidator.php`: the
//! days that a user can select.

use std::sync::Arc;

use kimai_rs::doctrine::entity::related;
use kimai_rs::user::User;
use kimai_rs::validator::{RuleContext, violate};
use kimai_rs::working_time::latest_approval;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use crate::entity::{REMOTE_WORK, date};
use crate::service::working_days;

/// `#[Constraints\RemoteWork]`.
#[derive(Debug, Clone, PartialEq)]
struct RemoteWorkRules {
    base: ConstraintBase,
}

impl RemoteWorkRules {
    const CLASS: &str = "KimaiPlugin\\RemoteWorkBundle\\Validator\\Constraints\\RemoteWork";

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(RemoteWorkRules {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

pub(crate) fn constraint() -> Arc<dyn Constraint> {
    let base = ConstraintBase::new(None, Value::Null);
    Arc::new(RemoteWorkRules { base })
}

/// The validator with the name of its class.
pub(crate) fn validator(
    rules: &Arc<RuleContext>,
) -> (String, Arc<dyn ConstraintValidatorInterface>) {
    let name = format!("{}Validator", RemoteWorkRules::CLASS);
    (name, Arc::new(RemoteWorkValidator(Arc::clone(rules))))
}

struct RemoteWorkValidator(Arc<RuleContext>);

impl ConstraintValidatorInterface for RemoteWorkValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Value::Object(work) = value else {
            return Ok(());
        };
        if !work.instance_of(REMOTE_WORK) {
            return Ok(());
        }
        let mut refuse =
            |path: &str, message: &str| violate(context, path, message, PhpArray::new());
        let Some(user) = related(work, "user")? else {
            return refuse("", "The user is required.");
        };
        let Some(date) = date(work)? else {
            return refuse("date", "The date is required.");
        };
        let user = User::from_entity(&user)?;
        let first = user.preference_date("work_start_day")?;
        if first.is_some_and(|first| date < first) {
            return refuse("date", "The date is before the user's first working day.");
        }
        let last = user.preference_date("work_last_day")?;
        if last.is_some_and(|last| date > last) {
            return refuse("date", "The date is after the user's last working day.");
        }
        let rules = &self.0;
        let approved = latest_approval(&rules.database, &user, Some(&rules.configuration))?;
        if approved.is_some_and(|approved| approved > date) {
            return refuse("date", "The date is locked and cannot be changed.");
        }
        if working_days(&user, &date, None)?.is_empty() {
            return refuse("date", "The selected date is not a working day.");
        }
        Ok(())
    }
}
