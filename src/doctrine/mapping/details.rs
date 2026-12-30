//! `src/Entity/CommentTableTypeTrait.php` and `src/Entity/Rate.php`: the
//! comments and the rates of an entity.

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::mapping::attributes::ClassAttributes;

use super::USER;
use super::property::{self, Property, class_attributes, column, join_column, unique};

/// The property with the entity that a comment or a rate belongs to.
fn owner(name: &str, class: &str) -> Property {
    Property::many_to_one(name, class, None, join_column(false, "CASCADE"))
}

/// Declares the class for the comments of an entity.
pub fn declare_comment(class: &'static str, table: &str, name: &str, owner_class: &str) {
    let created_at = column("created_at", "datetime").into();
    property::declare(
        class,
        class_attributes(class, table),
        vec![
            owner(name, owner_class),
            Property::id(),
            Property::nullable("message", "string", vec![column("message", "text").into()]),
            Property::many_to_one("createdBy", USER, None, join_column(false, "CASCADE")),
            Property::nullable("createdAt", "DateTime", vec![created_at]),
            Property::flag("pinned", "pinned", false),
        ],
    );
}

/// The class attributes of the rates: a user has one rate for an entity.
fn rate_attributes(class: &'static str, table: &str, name: &str) -> ClassAttributes {
    let entity = format!("{name}_id");
    class_attributes(class, table).class(unique(&["user_id", &entity]))
}

/// Declares the class for the rates of an entity.
pub fn declare_rate(class: &'static str, table: &str, name: &str, owner_class: &str) {
    let (rate, fixed) = (column("rate", "float"), column("fixed", "boolean"));
    property::declare(
        class,
        rate_attributes(class, table, name),
        vec![
            owner(name, owner_class),
            Property::id(),
            Property::many_to_one("user", USER, None, join_column(true, "CASCADE")),
            Property::with_default("rate", "float", Value::Float(0.0), rate),
            Property::optional("internalRate", "float", "internal_rate", "float"),
            Property::with_default("isFixed", "bool", Value::Bool(false), fixed),
        ],
    );
}
