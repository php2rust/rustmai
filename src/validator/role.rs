//! The constraints of `src/Entity/Role.php`, and
//! `src/Validator/Constraints/RoleName*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::{ConstraintValidatorInterface, Format, format_value};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::DOMAIN;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::text;
use crate::role::available_names;

/// `RoleName::ROLE_NAME_ERROR`.
const ROLE_NAME_ERROR: &str = "xd5hffg-dsfef3-426a-83d7-1f2d33hs5d85";
/// The fewest letters in the name of a role.
const FEWEST_LETTERS: usize = 5;

/// `RoleName`: a new name with the letters that a role can have.
#[derive(Debug, Clone, PartialEq)]
pub struct RoleName {
    base: ConstraintBase,
}

impl RoleName {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\RoleName";

    /// `new RoleName()`.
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

impl Default for RoleName {
    fn default() -> Self {
        Self::new()
    }
}

symfony_validator::constraint!(RoleName {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// Returns whether the name of a role has the correct form.
fn is_well_formed(name: &str) -> bool {
    name.len() >= FEWEST_LETTERS
        && name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
        && !name.contains("__")
        && !name.starts_with('_')
        && !name.ends_with('_')
}

/// `RoleNameValidator`.
pub(super) struct RoleNameValidator(pub Arc<RequestDatabase>);

impl ConstraintValidatorInterface for RoleNameValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let known = self
            .0
            .manager()
            .and_then(|manager| available_names(manager));
        let known = known.map_err(Error::php)?;
        if text(value).is_some_and(|name| !known.contains(&name) && is_well_formed(&name)) {
            return Ok(());
        }
        context
            .build_violation("This value is not a valid role name.")?
            .set_translation_domain(DOMAIN)
            .set_parameter("{{ value }}", format_value(value, Format::NONE))
            .set_code(ROLE_NAME_ERROR)
            .add_violation()
    }
}

/// `Role::ROLE_ERROR`.
const ROLE_ERROR: &str = "xd5hffg-dsfef3-426a-83d7-1f2d33hs5d84";

/// `Constraints\Role`: the roles of a user exist.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct KnownRoles {
    base: ConstraintBase,
}

impl KnownRoles {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\Role";

    /// `new Role(groups: [$group])`.
    pub(super) fn new(group: &str) -> Self {
        Self {
            base: ConstraintBase::new(Some(vec![group.to_owned()]), Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(KnownRoles {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `RoleValidator`.
pub(super) struct KnownRolesValidator(pub Arc<RequestDatabase>);

impl ConstraintValidatorInterface for KnownRolesValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let manager = self.0.manager()?;
        let known = available_names(manager)?;
        let roles = match value {
            Value::Array(roles) => roles.clone(),
            role => PhpArray::list([role.clone()]),
        };
        for role in roles.values() {
            if text(role).is_some_and(|role| known.contains(&role)) {
                continue;
            }
            context
                .build_violation("This value is not a valid role.")?
                .set_parameter("{{ value }}", format_value(role, Format::NONE))
                .set_code(ROLE_ERROR)
                .add_violation()?;
        }
        Ok(())
    }
}

/// Adds the constraints of a role.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("name")))?;
    metadata.add_property_constraint("name", Arc::new(NotNull::default_constraint()))?;
    metadata
        .add_property_constraint("name", Arc::new(NotBlank::new(NotBlankOptions::default())))?;
    let length = Length::new(LengthOptions {
        min: Some(5),
        max: Some(50),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint("name", Arc::new(length))?;
    Ok(())
}
