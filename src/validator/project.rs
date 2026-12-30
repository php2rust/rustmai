//! The constraints of `src/Entity/Project.php`, and
//! `src/Validator/Constraints/Project*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::details::{add_budget, add_not_null};
use super::hex_color::HexColor;
use super::tag::NoSpecialCharacters;
use super::{RuleContext, violate};
use crate::doctrine::entity::{id_of, read, text};
use crate::doctrine::mapping::PROJECT;
use crate::repository::project;

/// `Constraints\Project`: a project ends after it starts, and another one
/// cannot have the same number.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ProjectConstraint {
    base: ConstraintBase,
}

impl ProjectConstraint {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\Project";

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

symfony_validator::constraint!(ProjectConstraint {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `ProjectValidator`.
pub(super) struct ProjectValidator(pub(super) Arc<RuleContext>);

impl ProjectValidator {
    /// The number of the project, if another project has it.
    fn used_number(&self, project: &Object) -> Result<Option<String>, Error> {
        let setting = "project.allow_duplicate_number";
        if self.0.configuration.find(setting).is_truthy() {
            return Ok(None);
        }
        let Some(number) = text(&read(project, "number")?) else {
            return Ok(None);
        };
        let id = id_of(project)?;
        let ids = project::ids_with_number(self.0.database.manager()?, &number)?;
        let is_used = ids.into_iter().any(|other| Some(other) != id);
        Ok(is_used.then_some(number))
    }
}

impl ConstraintValidatorInterface for ProjectValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(project) = value.as_object() else {
            return Err(Error::unexpected_type(value, PROJECT));
        };
        let date = |property| read(project, property).map(|date| date_of(&date));
        if let (Some(start), Some(end)) = (date("start")?, date("end")?)
            && start.get_timestamp() > end.get_timestamp()
        {
            let message = "End date must not be earlier then start date.";
            violate(context, "end", message, PhpArray::new())?;
        }
        if let Some(number) = self.used_number(project)? {
            let message = "The number %number% is already used.";
            violate(context, "number", message, php_array!["%number%" => number])?;
        }
        Ok(())
    }
}

/// The shortest and the longest texts of the properties.
const LENGTHS: [(&str, Option<i64>, i64); 3] = [
    ("name", Some(2), 150),
    ("orderNumber", None, 50),
    ("number", None, 10),
];

/// Adds the constraints of a project. Those of one property have the order of
/// the original.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(ProjectConstraint::new()))?;
    for property in ["name", "number"] {
        metadata.add_property_constraint(property, Arc::new(NoSpecialCharacters::new()))?;
    }
    add_not_null(metadata, &["customer", "name"])?;
    for (property, min, max) in LENGTHS {
        let length = Length::new(LengthOptions {
            min,
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    metadata.add_property_constraint("color", Arc::new(HexColor::new()))?;
    add_budget(metadata)?;
    add_not_null(metadata, &["visible", "billable", "globalActivities"])
}
