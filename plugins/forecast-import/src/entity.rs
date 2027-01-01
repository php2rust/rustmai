//! `Entity/`: the decisions, the data of Forecast, the token and the imported
//! plans.

use kimai_rs::doctrine::entity::read;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::mapping::attributes::Column;
use planner::entity::PLANNED_ACTIVITY;

/// `Mapping::class`.
pub(crate) const MAPPING: &str = "KimaiPlugin\\ForecastImportBundle\\Entity\\Mapping";
/// `ImportedPlanning::class`.
pub(crate) const IMPORTED: &str = "KimaiPlugin\\ForecastImportBundle\\Entity\\ImportedPlanning";
/// `SavedToken::class`.
pub(crate) const TOKEN: &str = "KimaiPlugin\\ForecastImportBundle\\Entity\\SavedToken";
/// `Snapshot::class`.
pub(crate) const SNAPSHOT: &str = "KimaiPlugin\\ForecastImportBundle\\Entity\\Snapshot";

const TIME: &str = "datetime_immutable";
const DATE: &str = "date_immutable";
const DATE_CLASS: &str = "DateTimeImmutable";

const fn entity(class: &'static str, mapping: fn()) -> EntityClass {
    EntityClass {
        class,
        mapping,
        // No template uses a method of these classes.
        methods: || {},
        rules: |_| Ok(()),
    }
}

pub(crate) static ENTITIES: [EntityClass; 4] = [
    entity(MAPPING, map_mapping),
    entity(IMPORTED, map_imported),
    entity(TOKEN, map_token),
    entity(SNAPSHOT, map_snapshot),
];

/// A property with a date that is always there.
fn date(name: &str, column_name: &str, kind: &str) -> Property {
    Property::nullable(name, DATE_CLASS, vec![column(column_name, kind).into()])
}

fn map_mapping() {
    let part =
        |name, class| Property::many_to_one(name, class, None, join_column(true, "SET NULL"));
    let reservation = Column {
        nullable: true,
        ..column("reservation_id", "integer")
    };
    let properties = vec![
        Property::id(),
        Property::text("action", "action", 20, false),
        part("user", USER),
        part("customer", CUSTOMER),
        part("project", PROJECT),
        Property::nullable("reservation", "int", vec![reservation.into()]),
        Property::long_text("comment", "comment"),
        Property::flag("hadProject", "with_project", false),
        date("updatedAt", "updated_at", TIME),
        Property::text("kind", "kind", 20, false),
        Property::text("forecastKey", "forecast_key", 150, false),
    ];
    let attributes = class_attributes(MAPPING, "kimai2_forecast_import_mapping");
    declare(MAPPING, attributes, properties);
}

fn map_imported() {
    let assignment = column("forecast_assignment_id", "bigint");
    let activity = join_column(true, "SET NULL");
    let properties = vec![
        Property::id(),
        date("importedAt", "imported_at", TIME),
        Property::nullable("forecastAssignmentId", "int", vec![assignment.into()]),
        Property::many_to_one("plannedActivity", PLANNED_ACTIVITY, None, activity),
        date("partBegin", "part_begin", DATE),
        date("partEnd", "part_end", DATE),
        Property::text("fingerprint", "fingerprint", 40, false),
    ];
    let attributes = class_attributes(IMPORTED, "kimai2_forecast_import_planning");
    declare(IMPORTED, attributes, properties);
}

fn map_token() {
    let properties = vec![
        Property::id(),
        date("savedAt", "saved_at", TIME),
        Property::text("accountId", "account_id", 32, false),
        Property::long_text("encrypted", "encrypted"),
    ];
    let attributes = class_attributes(TOKEN, "kimai2_forecast_import_token");
    declare(TOKEN, attributes, properties);
}

fn map_snapshot() {
    let properties = vec![
        Property::id(),
        Property::text("accountId", "account_id", 32, false),
        date("fetchedAt", "fetched_at", TIME),
        Property::long_text("payload", "payload"),
    ];
    let attributes = class_attributes(SNAPSHOT, "kimai2_forecast_import_snapshot");
    declare(SNAPSHOT, attributes, properties);
}

/// `new \DateTimeImmutable()`.
pub(crate) fn now() -> Value {
    Value::new_object(DateTimeImmutable::now())
}

/// If a property with a yes or no is on.
pub(crate) fn is_on(entity: &Object, property: &str) -> Result<bool, Thrown> {
    Ok(read(entity, property)?.is_truthy())
}
