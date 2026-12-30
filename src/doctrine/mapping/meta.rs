//! The custom fields of an entity: the classes with `MetaTableTypeTrait`.

use php2rs_doctrine_orm::mapping::attributes::Column;

use super::property::{Property, class_attributes, column, declare, join_column, unique};

/// Declares the class with the custom fields of `$owner`. `field` is the
/// name of the property for the owner.
pub fn declare_meta(class: &'static str, table: &str, owner: &str, field: &str) {
    let value = Column {
        length: Some(65535),
        nullable: true,
        ..column("value", "text")
    };
    declare(
        class,
        class_attributes(class, table).class(unique(&[&format!("{field}_id"), "name"])),
        vec![
            Property::many_to_one(field, owner, Some("meta"), join_column(false, "CASCADE")),
            Property::id(),
            Property::text("name", "name", 50, false),
            Property::nullable("value", "string", vec![value.into()]),
            Property::flag("visible", "visible", false),
        ],
    );
}
