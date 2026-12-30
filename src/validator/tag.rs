//! The constraints of `src/Entity/Tag.php`, and
//! `src/Validator/Constraints/NoSpecialCharacters*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::Normalizer;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::DOMAIN;
use super::hex_color::HexColor;
use crate::doctrine::entity::text;

/// The characters that are not allowed in a name.
const SPECIAL_CHARACTERS: [&str; 4] = ["<", ">", "\"", "="];

/// `NoSpecialCharacters`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct NoSpecialCharacters {
    base: ConstraintBase,
}

impl NoSpecialCharacters {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\NoSpecialCharacters";

    pub(super) fn new() -> Self {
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

symfony_validator::constraint!(NoSpecialCharacters {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `NoSpecialCharactersValidator`.
pub(super) struct NoSpecialCharactersValidator;

impl ConstraintValidatorInterface for NoSpecialCharactersValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let name = text(value).unwrap_or_default();
        if !SPECIAL_CHARACTERS
            .iter()
            .any(|character| name.contains(character))
        {
            return Ok(());
        }
        context
            .build_violation("These characters are not allowed: {{ chars }}")?
            .set_translation_domain(DOMAIN)
            .set_parameter("{{ chars }}", SPECIAL_CHARACTERS.join(" "))
            .add_violation()
    }
}

/// Adds the constraints of a tag.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("name")))?;
    metadata.add_property_constraint("color", Arc::new(HexColor::new()))?;
    metadata.add_property_constraint("name", Arc::new(NoSpecialCharacters::new()))?;
    metadata
        .add_property_constraint("name", Arc::new(NotBlank::new(NotBlankOptions::default())))?;
    let length = Length::new(LengthOptions {
        min: Some(2),
        max: Some(100),
        normalizer: Some(Normalizer::trim()),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint("name", Arc::new(length))?;
    let comma = Regex::new(RegexOptions {
        pattern: Some("/,/".to_owned()),
        message: Some("Tag name cannot contain comma".to_owned()),
        r#match: Some(false),
        ..RegexOptions::default()
    })?;
    metadata.add_property_constraint("name", Arc::new(comma))?;
    metadata.add_property_constraint("visible", Arc::new(NotNull::default_constraint()))?;
    Ok(())
}
