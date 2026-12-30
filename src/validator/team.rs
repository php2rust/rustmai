//! The constraints of `src/Entity/Team.php` and `src/Entity/TeamMember.php`,
//! and `src/Validator/Constraints/Team*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::count::{Count, CountOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::details::add_not_null;
use super::hex_color::HexColor;
use super::tag::NoSpecialCharacters;
use super::violate;
use crate::team::has_teamleads;

/// `Constraints\Team`: a member leads the team.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TeamConstraint {
    base: ConstraintBase,
}

impl TeamConstraint {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\Team";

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

symfony_validator::constraint!(TeamConstraint {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `TeamValidator`.
pub(super) struct TeamValidator;

impl ConstraintValidatorInterface for TeamValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(team) = value.as_object() else {
            return Ok(());
        };
        if has_teamleads(team)? {
            return Ok(());
        }
        let message = "At least one team leader must be assigned to the team.";
        violate(context, "members", message, PhpArray::new())
    }
}

/// Adds the constraints of a team.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("name")))?;
    metadata.add_constraint(Arc::new(TeamConstraint::new()))?;
    let length = Length::new(LengthOptions {
        min: Some(2),
        max: Some(100),
        ..LengthOptions::default()
    })?;
    let count = Count::new(CountOptions {
        min: Some(1),
        ..CountOptions::default()
    })?;
    let constraints: [(&str, Arc<dyn Constraint>); 5] = [
        ("name", Arc::new(NoSpecialCharacters::new())),
        ("name", Arc::new(NotBlank::new(NotBlankOptions::default()))),
        ("name", Arc::new(length)),
        ("members", Arc::new(count)),
        ("color", Arc::new(HexColor::new())),
    ];
    for (property, constraint) in constraints {
        metadata.add_property_constraint(property, constraint)?;
    }
    Ok(())
}

/// Adds the constraints of a member.
pub(super) fn add_member_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    add_not_null(metadata, &["user", "team", "teamlead"])
}
