//! `src/Entity/User.php` and `src/Entity/UserPreference.php`.

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_orm::mapping::attributes::{Column, OneToMany};

use super::property::{self, Property, class_attributes, column, join_column, unique};
use super::{TEAM_MEMBER, USER, USER_PREFERENCE};

/// The properties of `User` that have a column.
fn user_properties() -> Vec<Property> {
    let preferences = OneToMany {
        target_entity: Some(USER_PREFERENCE.into()),
        mapped_by: Some("user".into()),
        cascade: Some(vec!["persist".into()]),
        ..OneToMany::default()
    };
    let confirmation_token = Column {
        length: Some(180),
        unique: true,
        nullable: true,
        ..column("confirmation_token", "string")
    };
    vec![
        Property::id(),
        Property::text("alias", "alias", 60, true),
        Property::optional("registeredAt", "DateTime", "registration_date", "datetime"),
        Property::text("title", "title", 50, true),
        Property::text("avatar", "avatar", 255, true),
        Property::text("apiToken", "api_token", 255, true),
        Property::nullable(
            "preferences",
            "Doctrine\\Common\\Collections\\Collection",
            vec![preferences.into()],
        ),
        Property::orphans_removed("memberships", TEAM_MEMBER, "user"),
        Property::text("auth", "auth", 20, true).starts_with(Value::from("kimai")),
        Property::text("username", "username", 180, false),
        Property::text("email", "email", 180, false),
        Property::text("accountNumber", "account", 30, true),
        Property::with_default(
            "enabled",
            "bool",
            Value::Bool(false),
            column("enabled", "boolean"),
        ),
        Property::nullable(
            "password",
            "string",
            vec![column("password", "string").into()],
        ),
        // It is not stored.
        Property::nullable("plainPassword", "string", vec![]),
        // It is not stored.
        Property::nullable("plainApiToken", "string", vec![]),
        Property::optional("lastLogin", "DateTime", "last_login", "datetime"),
        Property::nullable(
            "confirmationToken",
            "string",
            vec![confirmation_token.into()],
        ),
        Property::optional(
            "passwordRequestedAt",
            "DateTimeImmutable",
            "password_requested_at",
            "datetime_immutable",
        ),
        Property::with_default(
            "roles",
            "array",
            Value::Array(php_array![]),
            column("roles", "json"),
        ),
        Property::text("totpSecret", "totp_secret", 255, true),
        Property::flag("totpEnabled", "totp_enabled", false),
        Property::flag("systemAccount", "system_account", false),
        Property::many_to_one("supervisor", USER, None, join_column(true, "SET NULL")),
        Property::optional(
            "signatureDate",
            "DateTimeImmutable",
            "signature_date",
            "datetime_immutable",
        ),
        Property::color(),
    ]
}

/// The properties of `UserPreference` that have a column.
fn preference_properties() -> Vec<Property> {
    vec![
        Property::id(),
        Property::many_to_one(
            "user",
            USER,
            Some("preferences"),
            join_column(false, "CASCADE"),
        ),
        Property::text("name", "name", 50, false),
        Property::text("value", "value", 255, true),
        // The database does not have these: how a form shows the preference.
        Property::nullable("type", "string", vec![]),
        Property::unmapped("enabled", "bool", Value::Bool(true)),
        Property::unmapped("constraints", "array", PhpArray::new().into()),
        Property::unmapped("options", "array", PhpArray::new().into()),
        Property::unmapped("order", "int", Value::Int(1000)),
        Property::unmapped("section", "string", Value::from("default")),
    ]
}

/// Declares `User` and `UserPreference`.
pub fn declare() {
    property::declare(
        USER,
        class_attributes(USER, "kimai2_users")
            .class(unique(&["username"]))
            .class(unique(&["email"])),
        user_properties(),
    );
    property::declare(
        USER_PREFERENCE,
        class_attributes(USER_PREFERENCE, "kimai2_user_preferences")
            .class(unique(&["user_id", "name"])),
        preference_properties(),
    );
}
