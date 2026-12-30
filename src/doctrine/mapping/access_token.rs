//! `src/Entity/AccessToken.php`.

use php2rs_compatibility_tools::value::Value;

use super::property::{self, Property, class_attributes, join_column, unique};
use super::{ACCESS_TOKEN, USER};

/// Declares `AccessToken`.
pub fn declare() {
    property::declare(
        ACCESS_TOKEN,
        class_attributes(ACCESS_TOKEN, "kimai2_access_token").class(unique(&["token"])),
        vec![
            Property::id(),
            Property::many_to_one("user", USER, None, join_column(false, "CASCADE")),
            Property::text("token", "token", 100, false),
            // Only the object that made the token has it: it is not stored.
            Property::unmapped("plainToken", "string", Value::from("")),
            Property::text("name", "name", 50, false),
            Property::changed_at("lastUsage", "last_usage"),
            Property::changed_at("expiresAt", "expires_at"),
        ],
    );
}
