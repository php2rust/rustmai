//! `src/Entity/ExportTemplate.php`.

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::EXPORT_TEMPLATE;
use super::property::{self, Property, class_attributes, column, unique};

/// Declares `ExportTemplate`.
pub fn declare() {
    let array = |name: &str| {
        let empty = Value::Array(PhpArray::new());
        Property::with_default(name, "array", empty, column(name, "json"))
    };
    property::declare(
        EXPORT_TEMPLATE,
        class_attributes(EXPORT_TEMPLATE, "kimai2_export_templates").class(unique(&["title"])),
        vec![
            Property::id(),
            Property::text("title", "title", 100, false),
            Property::text("renderer", "renderer", 20, false).starts_with("csv".into()),
            Property::text("language", "language", 35, true),
            array("columns"),
            array("options"),
        ],
    );
}
