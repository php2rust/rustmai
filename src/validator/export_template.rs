//! The constraints of `src/Entity/ExportTemplate.php`, and
//! `src/Validator/Constraints/ExportRenderer*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::count::{Count, CountOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::locale::{Locale, LocaleOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::DOMAIN;
use crate::doctrine::entity::text;

/// The formats that a template can have.
pub const RENDERERS: [&str; 3] = ["csv", "xlsx", "pdf"];

/// `ExportRenderer`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ExportRenderer {
    base: ConstraintBase,
}

impl ExportRenderer {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\ExportRenderer";
    const UNKNOWN_TYPE: &str = "kimai-export-type-00";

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

symfony_validator::constraint!(ExportRenderer {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `ExportRendererValidator`.
pub(super) struct ExportRendererValidator;

impl ConstraintValidatorInterface for ExportRendererValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(name) = text(value) else {
            return Ok(());
        };
        if RENDERERS.contains(&name.as_str()) {
            return Ok(());
        }
        context
            .build_violation("Unknown exporter type.")?
            .set_parameter("{{ value }}", format!("\"{name}\""))
            .set_translation_domain(DOMAIN)
            .set_code(ExportRenderer::UNKNOWN_TYPE)
            .add_violation()
    }
}

/// Adds the constraints of a template.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let not_blank = || Arc::new(NotBlank::new(NotBlankOptions::default()));
    let length = |min, max| {
        Length::new(LengthOptions {
            min: Some(min),
            max: Some(max),
            ..LengthOptions::default()
        })
    };
    metadata.add_constraint(Arc::new(UniqueEntity::new("title")))?;
    metadata.add_property_constraint("title", not_blank())?;
    metadata.add_property_constraint("title", Arc::new(length(1, 100)?))?;
    metadata.add_property_constraint("renderer", Arc::new(ExportRenderer::new()))?;
    metadata.add_property_constraint("renderer", not_blank())?;
    metadata.add_property_constraint("language", Arc::new(length(2, 35)?))?;
    let locale = Locale::new(LocaleOptions::default());
    metadata.add_property_constraint("language", Arc::new(locale))?;
    let count = Count::new(CountOptions {
        min: Some(1),
        ..CountOptions::default()
    })?;
    metadata.add_property_constraint("columns", Arc::new(count))?;
    for property in ["columns", "options"] {
        let not_null = NotNull::default_constraint();
        metadata.add_property_constraint(property, Arc::new(not_null))?;
    }
    Ok(())
}
