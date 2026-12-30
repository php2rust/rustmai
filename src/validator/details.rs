//! The constraints of `src/Entity/CommentTableTypeTrait.php`,
//! `src/Entity/Rate.php` and `src/Entity/BudgetTrait.php`, and the rule for
//! the number of `ProjectValidator.php` and `ActivityValidator.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::{RuleContext, violate};
use crate::doctrine::entity::{id_of, read, text};

/// Refuses a number that another entity has, if the setting does not allow
/// it. `ids` gives the entities with a number.
pub(super) fn check_number(
    rules: &RuleContext,
    context: &mut ExecutionContext,
    entity: &Object,
    setting: &str,
    ids: fn(&EntityManager, &str) -> Result<Vec<i64>, Thrown>,
) -> Result<(), Error> {
    if rules.configuration.find(setting).is_truthy() {
        return Ok(());
    }
    let Some(number) = text(&read(entity, "number")?) else {
        return Ok(());
    };
    let id = id_of(entity)?;
    let ids = ids(rules.database.manager()?, &number)?;
    if ids.into_iter().any(|other| Some(other) != id) {
        let message = "The number %number% is already used.";
        violate(context, "number", message, php_array!["%number%" => number])?;
    }
    Ok(())
}

/// Refuses `null` in these properties.
pub(super) fn add_not_null(metadata: &mut ClassMetadata, properties: &[&str]) -> Result<(), Error> {
    for property in properties {
        let constraint = NotNull::default_constraint();
        metadata.add_property_constraint(property, Arc::new(constraint))?;
    }
    Ok(())
}

/// Adds the constraints of an entity with budgets.
pub(super) fn add_budget(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let limits = [
        ("budget", Value::Float(900_000_000_000.0)),
        ("timeBudget", Value::Int(2_145_600_000)),
    ];
    for (property, max) in limits {
        let range = Range::new(RangeOptions {
            min: Value::Int(0),
            max,
            ..RangeOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(range))?;
        add_not_null(metadata, &[property])?;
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
