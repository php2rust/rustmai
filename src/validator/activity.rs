//! The constraints of `src/Entity/Activity.php`, and
//! `src/Validator/Constraints/Activity*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::RuleContext;
use super::details::{add_budget, add_not_null, check_number};
use super::hex_color::HexColor;
use super::tag::NoSpecialCharacters;
use crate::doctrine::mapping::ACTIVITY;
use crate::repository::activity;

/// `Constraints\Activity`: another activity cannot have the same number.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ActivityConstraint {
    base: ConstraintBase,
}

impl ActivityConstraint {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\Activity";

    fn new() -> Self {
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

symfony_validator::constraint!(ActivityConstraint {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `ActivityValidator`.
pub(super) struct ActivityValidator(pub(super) Arc<RuleContext>);

impl ConstraintValidatorInterface for ActivityValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(activity) = value.as_object() else {
            return Err(Error::unexpected_type(value, ACTIVITY));
        };
        let setting = "activity.allow_duplicate_number";
        check_number(
            &self.0,
            context,
            activity,
            setting,
            activity::ids_with_number,
        )
    }
}

/// Adds the constraints of an activity. Those of one property have the order
/// of the original.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(ActivityConstraint::new()))?;
    for property in ["name", "number"] {
        metadata.add_property_constraint(property, Arc::new(NoSpecialCharacters::new()))?;
    }
    let not_blank = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("name", Arc::new(not_blank))?;
    for (property, min, max) in [("name", Some(2), 150), ("number", None, 10)] {
        let length = Length::new(LengthOptions {
            min,
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    metadata.add_property_constraint("color", Arc::new(HexColor::new()))?;
    add_budget(metadata)?;
    add_not_null(metadata, &["visible", "billable"])
}
