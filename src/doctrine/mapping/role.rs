//! `src/Entity/Role.php` and `src/Entity/RolePermission.php`.

use super::property::{self, Property, class_attributes, join_column, unique};
use super::{ROLE, ROLE_PERMISSION};

/// Declares `Role` and `RolePermission`.
pub fn declare() {
    property::declare(
        ROLE,
        class_attributes(ROLE, "kimai2_roles").class(unique(&["name"])),
        vec![Property::id(), Property::text("name", "name", 50, false)],
    );
    property::declare(
        ROLE_PERMISSION,
        class_attributes(ROLE_PERMISSION, "kimai2_roles_permissions")
            .class(unique(&["role_id", "permission"])),
        vec![
            Property::id(),
            Property::many_to_one("role", ROLE, None, join_column(false, "CASCADE")),
            Property::text("permission", "permission", 50, false),
            Property::flag("allowed", "allowed", false),
        ],
    );
}
