//! A port of [`GlorpenDurationBundle`](https://github.com/glorpen/kimai-duration-plugin).
//!
//! An activity, a project or a customer can have its own number of minutes to
//! which the durations are rounded.

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::related;
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::own_field::{self, Location, OwnField, Owner};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use symfony_form::extension::core::types::number_type;
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::comparisons::PositiveOrZero;

/// `META_FIELD_NAME`.
const FIELD: &str = "glorpen_duration";

/// The field had another name before version 2.0.
static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20220506091813",
    include_str!("../migrations/Version20220506091813.sql"),
)];

/// `setUpMetaField($field)`.
fn fields(owner: Owner) -> Vec<OwnField> {
    if ![Owner::Activity, Owner::Project, Owner::Customer].contains(&owner) {
        return Vec::new();
    }
    let options = php_array![
        "label" => "Rounding of the duration in minutes (0 = deactivated)",
        "help" => "Leave empty to use global values",
    ];
    vec![OwnField {
        label: Some("Duration rounding".to_owned()),
        is_visible: false,
        constraints: vec![Arc::new(PositiveOrZero::new(
            ZeroComparisonOptions::default(),
        ))],
        options,
        ..OwnField::new(FIELD, number_type::CLASS)
    }]
}

/// `getValue($entity)`.
fn minutes(entity: Option<&Object>) -> Result<Option<i64>, Thrown> {
    let field = entity.map(|entity| own_field::field(entity, FIELD));
    let Some(field) = field.transpose()?.flatten() else {
        return Ok(None);
    };
    let value = own_field::value(&field)?;
    Ok((!value.is_null()).then(|| to_int(&value)))
}

/// The plugin.
pub struct GlorpenDuration;

impl Plugin for GlorpenDuration {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "GlorpenDurationBundle",
            name: "Overridable duration rounding",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_glorpen_duration",
            namespace: "KimaiPlugin\\GlorpenDurationBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        Ok(fields(owner))
    }

    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        Ok(fields(owner))
    }

    fn duration_step(&self, record: &Timesheet) -> Result<Option<i64>, Thrown> {
        if let Some(minutes) = minutes(record.activity()?.as_ref())? {
            return Ok(Some(minutes));
        }
        let project = record.project()?;
        if let Some(minutes) = minutes(project.as_ref())? {
            return Ok(Some(minutes));
        }
        let customer = project.map(|project| related(&project, "customer"));
        minutes(customer.transpose()?.flatten().as_ref())
    }
}
