//! `src/Entity/Timesheet.php`, `src/Entity/TimesheetMeta.php` and
//! `src/Entity/Tag.php`.

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_orm::mapping::attributes::{
    Column, HasLifecycleCallbacks, JoinColumnProperties,
};

use super::meta::declare_meta;
use super::property::{self, Property, class_attributes, column, join_column, unique};
use super::{ACTIVITY, PROJECT, TAG, TIMESHEET, TIMESHEET_META, USER};

/// The properties of `Timesheet` that have a column.
fn properties() -> Vec<Property> {
    let user = JoinColumnProperties {
        nullable: Some(false),
        on_delete: Value::from("CASCADE"),
        ..JoinColumnProperties::named("`user`", "id")
    };
    let category = Column {
        length: Some(10),
        options: php_array!["default" => "work"],
        ..column("category", "string")
    };
    vec![
        Property::id(),
        Property::nullable(
            "date",
            "DateTimeImmutable",
            vec![column("date_tz", "date_immutable").into()],
        ),
        Property::nullable(
            "begin",
            "DateTime",
            vec![column("start_time", "datetime").into()],
        ),
        Property::optional("end", "DateTime", "end_time", "datetime"),
        Property::text("timezone", "timezone", 64, false),
        Property::optional("duration", "int", "duration", "integer").starts_with(Value::Int(0)),
        Property::optional("break", "int", "break", "integer").starts_with(Value::Int(0)),
        Property::many_to_one("user", USER, None, user),
        Property::many_to_one("activity", ACTIVITY, None, join_column(false, "CASCADE")),
        Property::many_to_one("project", PROJECT, None, join_column(false, "CASCADE")),
        Property::long_text("description", "description"),
        Property::with_default("rate", "float", Value::Float(0.0), column("rate", "float")),
        Property::optional("internalRate", "float", "internal_rate", "float"),
        Property::optional("fixedRate", "float", "fixed_rate", "float"),
        Property::optional("hourlyRate", "float", "hourly_rate", "float"),
        Property::flag("exported", "exported", false),
        Property::flag("billable", "billable", true),
        // The last two are not stored.
        Property::nullable("billableMode", "string", vec![]).starts_with(Value::from("default")),
        Property::nullable("localized", "bool", vec![]).starts_with(Value::Bool(false)),
        Property::nullable("category", "string", vec![category.into()])
            .starts_with(Value::from("work")),
        Property::many_to_many(
            "tags",
            TAG,
            None,
            "kimai2_timesheet_tags",
            ["timesheet_id", "tag_id"],
        ),
        Property::one_to_many("meta", TIMESHEET_META, "timesheet"),
        Property::changed_at("modifiedAt", "modified_at"),
    ]
}

/// Declares `Timesheet`, its custom fields, and `Tag`.
pub fn declare() {
    let timesheet = class_attributes(TIMESHEET, "kimai2_timesheet").class(HasLifecycleCallbacks);
    property::declare(TIMESHEET, timesheet, properties());
    declare_meta(
        TIMESHEET_META,
        "kimai2_timesheet_meta",
        TIMESHEET,
        "timesheet",
    );
    property::declare(
        TAG,
        class_attributes(TAG, "kimai2_tags").class(unique(&["name"])),
        vec![
            Property::id(),
            Property::text("name", "name", 100, false),
            Property::flag("visible", "visible", true),
            Property::color(),
        ],
    );
}
