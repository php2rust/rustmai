//! The constraints of `src/Entity/CommentTableTypeTrait.php` and
//! `src/Entity/Rate.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// Refuses `null` in these properties.
pub(super) fn add_not_null(metadata: &mut ClassMetadata, properties: &[&str]) -> Result<(), Error> {
    for property in properties {
        let constraint = NotNull::default_constraint();
        metadata.add_property_constraint(property, Arc::new(constraint))?;
    }
    Ok(())
}

/// Adds the constraints of a comment on the entity in the property `owner`.
pub(super) fn add_comment_constraints(
    metadata: &mut ClassMetadata,
    owner: &str,
) -> Result<(), Error> {
    let properties = [owner, "message", "createdBy", "createdAt", "pinned"];
    add_not_null(metadata, &properties)
}

/// Adds the constraints of a rate for the entity in the property `owner`: a
/// user has one rate, and there is one for all other users.
pub(super) fn add_rate_constraints(metadata: &mut ClassMetadata, owner: &str) -> Result<(), Error> {
    let fields = PhpArray::list(["user", owner].map(Value::from));
    let mut unique = UniqueEntity::new(fields);
    unique.ignore_null = Value::Bool(false);
    metadata.add_constraint(Arc::new(unique))?;
    let at_least_zero = GreaterThanOrEqual::new(ComparisonOptions {
        value: Value::Int(0),
        ..ComparisonOptions::default()
    })?;
    metadata.add_property_constraint("rate", Arc::new(at_least_zero))?;
    add_not_null(metadata, &[owner, "isFixed"])
}
