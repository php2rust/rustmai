//! The mapping of `src/Entity/*.php` for Doctrine: the properties of each
//! class with their `#[ORM\...]` attributes.

use std::sync::{Arc, Once};

use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use php2rs_doctrine_orm::mapping::attributes::{
    ChangeTrackingPolicy, ClassAttributes, Column, Entity, GeneratedValue, Id, JoinColumn,
    JoinColumnProperties, ManyToOne, MappingAttribute, OneToMany, Table, UniqueConstraint,
    register_attributes,
};
use php2rs_doctrine_orm::mapping::driver::attribute_driver::Paths;
use php2rs_doctrine_orm::mapping::register_orm_classes;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::mapping::driver::ClassNames;
use php2rs_doctrine_persistence::php_reflection::{
    ClassInfo, PropertyInfo, Visibility, register_class,
};

/// `App\Entity\User`.
pub const USER: &str = "App\\Entity\\User";
/// `App\Entity\UserPreference`.
pub const USER_PREFERENCE: &str = "App\\Entity\\UserPreference";

/// A mapped property: how PHP declares it, and its attributes.
struct Property {
    info: PropertyInfo,
    attributes: Vec<MappingAttribute>,
}

impl Property {
    /// `private ?$php_type $name = null`.
    fn nullable(name: &str, php_type: &str, attributes: Vec<MappingAttribute>) -> Self {
        let info = PropertyInfo::typed(name, php_type, true).default_value(Value::Null);
        Self {
            info: info.visibility(Visibility::Private),
            attributes,
        }
    }

    /// `private $php_type $name = $default`.
    fn with_default(name: &str, php_type: &str, default: Value, column: Column) -> Self {
        let info = PropertyInfo::typed(name, php_type, false).default_value(default);
        Self {
            info: info.visibility(Visibility::Private),
            attributes: vec![column.into()],
        }
    }

    /// The generated `$id`.
    fn id() -> Self {
        let attributes = vec![
            Id::default().into(),
            GeneratedValue::default().into(),
            column("id", "integer").into(),
        ];
        Self::nullable("id", "int", attributes)
    }

    /// A `?string` property whose column has a length.
    fn text(name: &str, column_name: &str, length: i64, nullable: bool) -> Self {
        let column = Column {
            length: Some(length),
            nullable,
            ..column(column_name, "string")
        };
        Self::nullable(name, "string", vec![column.into()])
    }

    /// A date property that can be `null`.
    fn date(name: &str, column_name: &str, php_type: &str, doctrine_type: &str) -> Self {
        let column = Column {
            nullable: true,
            ..column(column_name, doctrine_type)
        };
        Self::nullable(name, php_type, vec![column.into()])
    }

    /// `private bool $name = false` with `false` as the column's default.
    fn flag(name: &str, column_name: &str) -> Self {
        let column = Column {
            options: php_array!["default" => false],
            ..column(column_name, "boolean")
        };
        Self::with_default(name, "bool", Value::Bool(false), column)
    }
}

/// `#[ORM\Column(name: $name, type: $type)]`.
fn column(name: &str, doctrine_type: &str) -> Column {
    Column {
        name: Some(name.into()),
        r#type: Some(doctrine_type.into()),
        ..Column::default()
    }
}

/// `#[ORM\JoinColumn(nullable: $nullable, onDelete: $on_delete)]`.
fn join_column(nullable: bool, on_delete: &str) -> MappingAttribute {
    JoinColumn(JoinColumnProperties {
        nullable: Some(nullable),
        on_delete: Value::from(on_delete),
        ..JoinColumnProperties::default()
    })
    .into()
}

/// `#[ORM\UniqueConstraint(columns: $columns)]`.
fn unique(columns: &[&str]) -> UniqueConstraint {
    UniqueConstraint {
        columns: Some(columns.iter().map(|name| (*name).to_owned()).collect()),
        ..UniqueConstraint::default()
    }
}

/// `#[ORM\Entity]` and `#[ORM\Table(name: $table)]` with the change tracking
/// that Kimai's entities have.
fn class_attributes(class: &'static str, table: &str) -> ClassAttributes {
    ClassAttributes::new(class)
        .class(Table {
            name: Some(table.into()),
            ..Table::default()
        })
        .class(Entity::default())
        .class(ChangeTrackingPolicy {
            value: "DEFERRED_EXPLICIT".into(),
        })
}

/// Declares a class to the reflection and to the attribute reader.
fn declare(class: &'static str, mut attributes: ClassAttributes, properties: Vec<Property>) {
    let mut info = ClassInfo::class(class);
    for property in properties {
        attributes = attributes.property(property.info.name(), property.attributes);
        info = info.property(property.info);
    }
    register_class(info.new_instance(Arc::new(move || {
        let object = EntityObject::object(class);
        object.ok_or_else(|| Thrown::new("Error", format!("Class \"{class}\" not found"), 0))
    })));
    register_attributes(attributes);
}

/// The properties of `User` that have a column. `$memberships` is not here,
/// because the teams are not ported.
fn user_properties() -> Vec<Property> {
    let preferences = OneToMany {
        target_entity: Some(USER_PREFERENCE.into()),
        mapped_by: Some("user".into()),
        cascade: Some(vec!["persist".into()]),
        ..OneToMany::default()
    };
    let supervisor = ManyToOne {
        target_entity: Some(USER.into()),
        ..ManyToOne::default()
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
        Property::date("registeredAt", "registration_date", "DateTime", "datetime"),
        Property::text("title", "title", 50, true),
        Property::text("avatar", "avatar", 255, true),
        Property::text("apiToken", "api_token", 255, true),
        Property::nullable(
            "preferences",
            "Doctrine\\Common\\Collections\\Collection",
            vec![preferences.into()],
        ),
        Property::text("auth", "auth", 20, true),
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
        Property::date("lastLogin", "last_login", "DateTime", "datetime"),
        Property::nullable(
            "confirmationToken",
            "string",
            vec![confirmation_token.into()],
        ),
        Property::date(
            "passwordRequestedAt",
            "password_requested_at",
            "DateTimeImmutable",
            "datetime_immutable",
        ),
        Property::with_default(
            "roles",
            "array",
            Value::Array(php_array![]),
            column("roles", "json"),
        ),
        Property::text("totpSecret", "totp_secret", 255, true),
        Property::flag("totpEnabled", "totp_enabled"),
        Property::flag("systemAccount", "system_account"),
        Property::nullable(
            "supervisor",
            USER,
            vec![supervisor.into(), join_column(true, "SET NULL")],
        ),
        Property::date(
            "signatureDate",
            "signature_date",
            "DateTimeImmutable",
            "datetime_immutable",
        ),
        Property::text("color", "color", 7, true),
    ]
}

/// The properties of `UserPreference` that have a column.
fn preference_properties() -> Vec<Property> {
    let user = ManyToOne {
        target_entity: Some(USER.into()),
        inversed_by: Some("preferences".into()),
        ..ManyToOne::default()
    };
    vec![
        Property::id(),
        Property::nullable(
            "user",
            USER,
            vec![user.into(), join_column(false, "CASCADE")],
        ),
        Property::text("name", "name", 50, false),
        Property::text("value", "value", 255, true),
    ]
}

/// Declares the entities, one time for the process.
pub fn register() {
    static DECLARED: Once = Once::new();
    DECLARED.call_once(|| {
        register_orm_classes();
        declare(
            USER,
            class_attributes(USER, "kimai2_users")
                .class(unique(&["username"]))
                .class(unique(&["email"])),
            user_properties(),
        );
        declare(
            USER_PREFERENCE,
            class_attributes(USER_PREFERENCE, "kimai2_user_preferences")
                .class(unique(&["user_id", "name"])),
            preference_properties(),
        );
    });
}

/// The classes, in place of the directory `src/Entity`.
pub fn paths() -> Paths {
    Paths::Locator(Arc::new(ClassNames::new([USER, USER_PREFERENCE])))
}
