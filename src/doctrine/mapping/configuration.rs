//! `src/Entity/Configuration.php`: a changed setting.

use super::CONFIGURATION;
use super::property::{self, Property, class_attributes, unique};

/// Declares `Configuration`.
pub fn declare() {
    property::declare(
        CONFIGURATION,
        class_attributes(CONFIGURATION, "kimai2_configuration").class(unique(&["name"])),
        vec![
            Property::id(),
            Property::text("name", "name", 100, false),
            Property::long_text("value", "value"),
        ],
    );
}
