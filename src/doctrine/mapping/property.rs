//! What the declarations of the entities share: a property with its
//! `#[ORM\...]` attributes, and the class attributes.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use php2rs_doctrine_orm::mapping::attributes::{
    ChangeTrackingPolicy, ClassAttributes, Column, Entity, GeneratedValue, Id, InverseJoinColumn,
    JoinColumn, JoinColumnProperties, JoinTable, ManyToMany, ManyToOne, MappingAttribute,
    OneToMany, Table, UniqueConstraint, register_attributes,
};
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::php_reflection::{
    ClassInfo, PropertyInfo, Visibility, register_class,
};

const COLLECTION: &str = "Doctrine\\Common\\Collections\\Collection";

/// A mapped property: how PHP declares it, and its attributes.
pub struct Property {
    info: PropertyInfo,
    attributes: Vec<MappingAttribute>,
}

impl Property {
    /// `private ?$php_type $name = null`.
    pub fn nullable(name: &str, php_type: &str, attributes: Vec<MappingAttribute>) -> Self {
        let info = PropertyInfo::typed(name, php_type, true).default_value(Value::Null);
        Self {
            info: info.visibility(Visibility::Private),
            attributes,
        }
    }

    /// `private $php_type $name = $default`.
    pub fn with_default(name: &str, php_type: &str, default: Value, column: Column) -> Self {
        let info = PropertyInfo::typed(name, php_type, false).default_value(default);
        Self {
            info: info.visibility(Visibility::Private),
            attributes: vec![column.into()],
        }
    }

    /// `private $php_type $name = $default`, without a column.
    pub fn unmapped(name: &str, php_type: &str, default: Value) -> Self {
        let info = PropertyInfo::typed(name, php_type, false).default_value(default);
        Self {
            info: info.visibility(Visibility::Private),
            attributes: Vec::new(),
        }
    }

    /// The property with another value than `null` in a new object.
    #[must_use]
    pub fn starts_with(self, value: Value) -> Self {
        Self {
            info: self.info.default_value(value),
            ..self
        }
    }

    /// The generated `$id`.
    pub fn id() -> Self {
        let attributes = vec![
            Id::default().into(),
            GeneratedValue::default().into(),
            column("id", "integer").into(),
        ];
        Self::nullable("id", "int", attributes)
    }

    /// A `?string` property whose column has a length.
    pub fn text(name: &str, column_name: &str, length: i64, nullable: bool) -> Self {
        let column = Column {
            length: Some(length),
            nullable,
            ..column(column_name, "string")
        };
        Self::nullable(name, "string", vec![column.into()])
    }

    /// A `?string` property with a long text, which can be `null`.
    pub fn long_text(name: &str, column_name: &str) -> Self {
        Self::optional(name, "string", column_name, "text")
    }

    /// A property whose column can be `null`.
    pub fn optional(name: &str, php_type: &str, column_name: &str, doctrine_type: &str) -> Self {
        let column = Column {
            nullable: true,
            ..column(column_name, doctrine_type)
        };
        Self::nullable(name, php_type, vec![column.into()])
    }

    /// `private bool $name = $default`, also as the column's default.
    pub fn flag(name: &str, column_name: &str, default: bool) -> Self {
        let column = Column {
            options: php_array!["default" => default],
            ..column(column_name, "boolean")
        };
        Self::with_default(name, "bool", Value::Bool(default), column)
    }

    /// `$color` of `ColorTrait`.
    pub fn color() -> Self {
        Self::text("color", "color", 7, true)
    }

    /// The date and time that `CreatedTrait` and `ModifiedTrait` add.
    pub fn changed_at(name: &str, column_name: &str) -> Self {
        let php_type = "DateTimeImmutable";
        Self::optional(name, php_type, column_name, "datetime_immutable")
    }

    /// The properties of `BudgetTrait`.
    pub fn budget() -> [Self; 3] {
        let budget = column("budget", "float");
        let time_budget = column("time_budget", "integer");
        [
            Self::with_default("budget", "float", Value::Float(0.0), budget),
            Self::with_default("timeBudget", "int", Value::Int(0), time_budget),
            Self::text("budgetType", "budget_type", 10, true),
        ]
    }

    /// `private ?$target $name = null` with `#[ORM\ManyToOne]`.
    pub fn many_to_one(
        name: &str,
        target: &str,
        inversed_by: Option<&str>,
        join: JoinColumnProperties,
    ) -> Self {
        let association = ManyToOne {
            target_entity: Some(target.into()),
            inversed_by: inversed_by.map(Into::into),
            ..ManyToOne::default()
        };
        Self::nullable(
            name,
            target,
            vec![association.into(), JoinColumn(join).into()],
        )
    }

    /// `private Collection $name`, which the constructor fills.
    fn collection(name: &str, attributes: Vec<MappingAttribute>) -> Self {
        let info = PropertyInfo::typed(name, COLLECTION, false);
        Self {
            info: info.visibility(Visibility::Private),
            attributes,
        }
    }

    /// A collection with `#[ORM\OneToMany(cascade: ['persist'])]`.
    pub fn one_to_many(name: &str, target: &str, mapped_by: &str) -> Self {
        let association = OneToMany {
            target_entity: Some(target.into()),
            mapped_by: Some(mapped_by.into()),
            cascade: Some(vec!["persist".into()]),
            ..OneToMany::default()
        };
        Self::collection(name, vec![association.into()])
    }

    /// `$memberships` of a user: a membership without a user is deleted.
    pub fn orphans_removed(name: &str, target: &str, mapped_by: &str) -> Self {
        let association = OneToMany {
            target_entity: Some(target.into()),
            mapped_by: Some(mapped_by.into()),
            cascade: Some(vec!["persist".into()]),
            orphan_removal: true,
            ..OneToMany::default()
        };
        Self::collection(name, vec![association.into()])
    }

    /// `$members` of a team: a member that leaves the team is deleted.
    pub fn owned_by(name: &str, target: &str, mapped_by: &str) -> Self {
        let association = OneToMany {
            target_entity: Some(target.into()),
            mapped_by: Some(mapped_by.into()),
            cascade: Some(vec!["persist".into(), "remove".into()]),
            orphan_removal: true,
            ..OneToMany::default()
        };
        Self::collection(name, vec![association.into()])
    }

    /// A collection with `#[ORM\ManyToMany]` that owns the table `$table`.
    pub fn many_to_many(
        name: &str,
        target: &str,
        inversed_by: Option<&str>,
        table: &str,
        columns: [&str; 2],
    ) -> Self {
        let association = ManyToMany {
            inversed_by: inversed_by.map(Into::into),
            cascade: Some(vec!["persist".into()]),
            ..ManyToMany::new(target)
        };
        let table = JoinTable {
            name: Some(table.into()),
            ..JoinTable::default()
        };
        let [from, to] = columns.map(|column| JoinColumnProperties {
            on_delete: Value::from("CASCADE"),
            ..JoinColumnProperties::named(column, "id")
        });
        let attributes = vec![
            association.into(),
            table.into(),
            JoinColumn(from).into(),
            InverseJoinColumn(to).into(),
        ];
        Self::collection(name, attributes)
    }

    /// The other side of [`Property::many_to_many`].
    pub fn many_to_many_inverse(name: &str, target: &str, mapped_by: &str) -> Self {
        let association = ManyToMany {
            mapped_by: Some(mapped_by.into()),
            cascade: Some(vec!["persist".into()]),
            fetch: "EXTRA_LAZY".into(),
            ..ManyToMany::new(target)
        };
        Self::collection(name, vec![association.into()])
    }
}

/// `#[ORM\Column(name: $name, type: $type)]`.
pub fn column(name: &str, doctrine_type: &str) -> Column {
    Column {
        name: Some(name.into()),
        r#type: Some(doctrine_type.into()),
        ..Column::default()
    }
}

/// `#[ORM\JoinColumn(nullable: $nullable, onDelete: $on_delete)]`.
pub fn join_column(nullable: bool, on_delete: &str) -> JoinColumnProperties {
    JoinColumnProperties {
        nullable: Some(nullable),
        on_delete: Value::from(on_delete),
        ..JoinColumnProperties::default()
    }
}

/// `#[ORM\UniqueConstraint(columns: $columns)]`.
pub fn unique(columns: &[&str]) -> UniqueConstraint {
    UniqueConstraint {
        columns: Some(columns.iter().map(|name| (*name).to_owned()).collect()),
        ..UniqueConstraint::default()
    }
}

/// `#[ORM\Entity]` and `#[ORM\Table(name: $table)]` with the change tracking
/// that Kimai's entities have.
pub fn class_attributes(class: &'static str, table: &str) -> ClassAttributes {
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
pub fn declare(class: &'static str, attributes: ClassAttributes, properties: Vec<Property>) {
    declare_info(class, ClassInfo::class(class), attributes, properties);
}

/// Declares a class that implements an interface.
pub(super) fn declare_as(
    interface: &str,
    class: &'static str,
    attributes: ClassAttributes,
    properties: Vec<Property>,
) {
    let info = ClassInfo::class(class).implements(interface);
    declare_info(class, info, attributes, properties);
}

/// Declares a class whose methods or interfaces count for Doctrine.
pub fn declare_info(
    class: &'static str,
    mut info: ClassInfo,
    mut attributes: ClassAttributes,
    properties: Vec<Property>,
) {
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
