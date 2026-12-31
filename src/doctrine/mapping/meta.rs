//! The custom fields of an entity: the classes with `MetaTableTypeTrait`.

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::mapping::attributes::Column;
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};

use super::property::{Property, class_attributes, column, declare_as, join_column, unique};

/// `MetaTableTypeInterface::class`.
pub const META_FIELD: &str = "App\\Entity\\MetaTableTypeInterface";

/// Declares the class with the custom fields of `$owner`. `field` is the
/// name of the property for the owner.
pub fn declare_meta(class: &'static str, table: &str, owner: &str, field: &str) {
    let value = Column {
        length: Some(65535),
        nullable: true,
        ..column("value", "text")
    };
    register_class(ClassInfo::interface(META_FIELD));
    declare_as(
        META_FIELD,
        class,
        class_attributes(class, table).class(unique(&[&format!("{field}_id"), "name"])),
        vec![
            Property::many_to_one(field, owner, Some("meta"), join_column(false, "CASCADE")),
            Property::id(),
            Property::text("name", "name", 50, false),
            Property::nullable("value", "string", vec![value.into()]),
            Property::flag("visible", "visible", false),
            // The database does not have these: how a form shows the field.
            Property::nullable("label", "string", vec![]),
            Property::nullable("type", "string", vec![]),
            Property::unmapped("required", "bool", Value::Bool(false)),
            Property::unmapped("constraints", "array", PhpArray::new().into()),
            Property::unmapped("options", "array", PhpArray::new().into()),
            Property::unmapped("order", "int", Value::Int(0)),
            Property::nullable("data", "mixed", vec![]),
            Property::unmapped("updated", "bool", Value::Bool(false)),
            Property::nullable("section", "string", vec![]),
            Property::nullable("formTheme", "string", vec![]),
            Property::nullable("viewTheme", "string", vec![]),
        ],
    );
}
