//! The constraints of `src/Entity/AccessToken.php`.

use std::sync::Arc;

use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// Adds the constraints of a token.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("token")))?;
    metadata.add_property_constraint("user", Arc::new(NotNull::default_constraint()))?;
    for (property, max) in [("token", 100), ("name", 50)] {
        let not_blank = NotBlank::new(NotBlankOptions::default());
        metadata.add_property_constraint(property, Arc::new(not_blank))?;
        let length = Length::new(LengthOptions {
            min: Some(2),
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    Ok(())
}
