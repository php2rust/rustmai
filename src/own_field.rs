//! `src/Entity/MetaTableTypeTrait.php`, `src/Entity/EntityWithMetaFields.php`
//! and the events `*MetaDefinitionEvent` and `*MetaDisplayEvent`: the own
//! fields that plugins give to customers, time records and other entities.
//!
//! Such a field is an entity with a name and a value. A plugin defines how a
//! form shows it, and the database does not have this. Without its plugin, a
//! field is only a stored value (`isDefined()` is false).

use std::cmp::Reverse;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_form::extension::core::types::{checkbox_type, integer_type, number_type};
use symfony_form::php::declare_class;
use symfony_validator::constraint::Constraint;
use symfony_validator::validator::ConstraintObject;

use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::{items, read, read_text, text, write};
use crate::doctrine::mapping::meta::META_FIELD;
use crate::doctrine::mapping::{
    ACTIVITY, ACTIVITY_META, CUSTOMER, CUSTOMER_META, INVOICE, INVOICE_META, INVOICE_TEMPLATE,
    INVOICE_TEMPLATE_META, PROJECT, PROJECT_META, TIMESHEET, TIMESHEET_META,
};
use crate::doctrine::methods::{entity, getter};
use crate::form::fields::YES_NO_TYPE;
use crate::menu::Checker;
use crate::plugin::plugins;
use crate::timesheet::record::Timesheet;

/// An entity that can have own fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Activity,
    Customer,
    Invoice,
    InvoiceTemplate,
    Project,
    Timesheet,
}

impl Owner {
    const ALL: [Self; 6] = [
        Self::Activity,
        Self::Customer,
        Self::Invoice,
        Self::InvoiceTemplate,
        Self::Project,
        Self::Timesheet,
    ];

    const fn class(self) -> &'static str {
        match self {
            Self::Activity => ACTIVITY,
            Self::Customer => CUSTOMER,
            Self::Invoice => INVOICE,
            Self::InvoiceTemplate => INVOICE_TEMPLATE,
            Self::Project => PROJECT,
            Self::Timesheet => TIMESHEET,
        }
    }

    /// The class of the fields, and its property with the entity.
    const fn field(self) -> (&'static str, &'static str) {
        match self {
            Self::Activity => (ACTIVITY_META, "activity"),
            Self::Customer => (CUSTOMER_META, "customer"),
            Self::Invoice => (INVOICE_META, "invoice"),
            Self::InvoiceTemplate => (INVOICE_TEMPLATE_META, "template"),
            Self::Project => (PROJECT_META, "project"),
            Self::Timesheet => (TIMESHEET_META, "timesheet"),
        }
    }

    fn of(object: &Object) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|owner| object.instance_of(owner.class()))
    }
}

/// Where a list has columns for own fields (`getLocation()` of a
/// `*MetaDisplayEvent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    /// The list of the entities. For time records, it has only those of the
    /// user.
    List,
    /// A file with the entities, or with the records of an export.
    Export,
    /// The list with the time records of all users.
    TeamList,
    /// The table with the times of a week.
    QuickEntry,
}

/// The definition of an own field.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the two switches of `MetaTableTypeInterface`"
)]
pub struct OwnField {
    /// The name in the database: letters in lower case, digits and `_`.
    pub name: &'static str,
    /// The title, or the name of a message.
    pub label: Option<String>,
    /// The form type.
    pub class: &'static str,
    pub is_required: bool,
    /// The pages, the exports, the invoices and the API show the field.
    pub is_visible: bool,
    pub constraints: Vec<Arc<dyn Constraint>>,
    /// The options of the form type.
    pub options: PhpArray,
    /// The field with the smallest number is the first.
    pub order: i64,
    /// The part of the form, such as `invoice`.
    pub section: Option<&'static str>,
    /// The template that shows the value.
    pub view_template: Option<&'static str>,
    /// The value of a new entity.
    pub value: Value,
}

impl OwnField {
    /// A visible field that is not required.
    pub fn new(name: &'static str, class: &'static str) -> Self {
        Self {
            name,
            label: None,
            class,
            is_required: false,
            is_visible: true,
            constraints: Vec::new(),
            options: PhpArray::new(),
            order: 0,
            section: None,
            view_template: None,
            value: Value::Null,
        }
    }

    /// The field as an entity, for the forms and the templates.
    fn object(&self, owner: Owner) -> Result<Object, Thrown> {
        let field = construct(owner.field().0, &[])?;
        let optional = |text: Option<&str>| text.map_or(Value::Null, Value::from);
        for (property, value) in [
            ("name", self.name.into()),
            ("label", optional(self.label.as_deref())),
            ("type", self.class.into()),
            ("required", self.is_required.into()),
            ("visible", self.is_visible.into()),
            ("constraints", ConstraintObject::list(&self.constraints)),
            ("options", self.options.clone().into()),
            ("order", self.order.into()),
            ("section", optional(self.section)),
            ("viewTheme", optional(self.view_template)),
        ] {
            write(&field, property, value)?;
        }
        if !self.value.is_null() {
            set_value(&field, self.value.clone())?;
        }
        Ok(field)
    }
}

/// `getMetaField($name)`.
///
/// # Errors
///
/// The object has no own fields, or the database does not answer.
pub fn field(entity: &Object, name: &str) -> Result<Option<Object>, Thrown> {
    find(&items(entity, "meta")?, name)
}

/// The field with a name in a list.
pub(crate) fn find(fields: &[Object], name: &str) -> Result<Option<Object>, Thrown> {
    for field in fields {
        if read_text(field, "name")?.eq_ignore_ascii_case(name) {
            return Ok(Some(field.clone()));
        }
    }
    Ok(None)
}

/// `merge($meta)`: a stored field gets the definition of a plugin.
pub(crate) fn define(field: &Object, definition: &Object) -> Result<(), Thrown> {
    for property in ["constraints", "required", "visible", "options", "order"] {
        write(field, property, read(definition, property)?)?;
    }
    for property in ["viewTheme", "formTheme", "label", "type", "section"] {
        let value = read(definition, property)?;
        if !value.is_null() {
            write(field, property, value)?;
        }
    }
    Ok(())
}

/// `setMetaField($meta)`: the entity gets a new field, or a stored field gets
/// its definition.
///
/// # Errors
///
/// See [`field`].
pub fn set_field(entity: &Object, new: &Object) -> Result<(), Thrown> {
    let Some(owner) = Owner::of(entity) else {
        return Err(Thrown::new(
            "InvalidArgumentException",
            "The entity has no own fields.",
            0,
        ));
    };
    if owner == Owner::Timesheet {
        // Else Doctrine does not store a record of which nothing else changed.
        Timesheet::from_object(entity.clone()).mark_as_modified()?;
    }
    if let Some(stored) = field(entity, &read_text(new, "name")?)? {
        return define(&stored, new);
    }
    write(new, owner.field().1, Value::Object(entity.clone()))?;
    collection_object::add(&read(entity, "meta")?, Value::Object(new.clone()))
}

/// Gives an entity one field, as [`load`] does with the fields of all plugins.
///
/// # Errors
///
/// See [`field`].
pub fn add(entity: &Object, field: &OwnField) -> Result<(), Thrown> {
    Owner::of(entity).map_or(Ok(()), |owner| set_field(entity, &field.object(owner)?))
}

/// What a plugin can ask before it gives fields to an entity.
pub struct FieldContext<'a> {
    pub configuration: &'a SystemConfiguration,
    /// Answers if the signed-in user has a right.
    pub is_granted: Checker<'a, Thrown>,
}

/// `loadMetaFields($entity)`: the plugins define their fields for an entity.
///
/// # Errors
///
/// What a plugin or the database reports.
pub fn load(context: &FieldContext<'_>, entity: &Object) -> Result<(), Thrown> {
    let Some(owner) = Owner::of(entity) else {
        return Ok(());
    };
    let mut listeners: Vec<_> = plugins().iter().collect();
    listeners.sort_by_key(|plugin| Reverse(plugin.own_fields_priority()));
    for plugin in listeners {
        for field in plugin.own_fields(context, owner, entity)? {
            set_field(entity, &field.object(owner)?)?;
        }
    }
    Ok(())
}

/// `findMetaColumns($event)`: the own fields that a list shows as columns.
///
/// # Errors
///
/// What a plugin reports.
pub fn columns(owner: Owner, location: Location) -> Result<Vec<Object>, Thrown> {
    let mut columns = Vec::new();
    for plugin in plugins() {
        for field in plugin.own_columns(owner, location)? {
            columns.push(field.object(owner)?);
        }
    }
    Ok(columns)
}

/// `getLabel()`.
///
/// # Errors
///
/// The object is no field.
pub fn label(field: &Object) -> Result<String, Thrown> {
    let label = text(&read(field, "label")?);
    label.map_or_else(|| read_text(field, "name"), Ok)
}

/// `getName()`.
///
/// # Errors
///
/// The object is no field.
pub fn name(field: &Object) -> Result<String, Thrown> {
    Ok(read_text(field, "name")?.to_lowercase())
}

/// `getValue()`: the form type gives the type of the value.
///
/// # Errors
///
/// The object is no field.
pub fn value(field: &Object) -> Result<Value, Thrown> {
    let is_changed = read(field, "updated")?.is_truthy();
    let value = read(field, if is_changed { "data" } else { "value" })?;
    let class = text(&read(field, "type")?);
    Ok(match (class.as_deref(), &value) {
        (Some(YES_NO_TYPE | checkbox_type::CLASS), Value::String(_) | Value::Int(_)) => {
            value.is_truthy().into()
        }
        (Some(integer_type::CLASS), Value::String(_)) => to_int(&value).into(),
        (Some(number_type::CLASS), Value::String(_)) => to_float(&value).into(),
        _ => value,
    })
}

/// `setValue($value)`. The database gets only a text; a form also gets back
/// another value, such as an array, that it put there.
///
/// # Errors
///
/// The object is no field.
pub fn set_value(field: &Object, value: Value) -> Result<(), Thrown> {
    let is_scalar = !matches!(value, Value::Null | Value::Array(_) | Value::Object(_));
    let class = text(&read(field, "type")?);
    // The database cannot find the empty text of an unchecked box.
    let stored = if matches!(class.as_deref(), Some(YES_NO_TYPE | checkbox_type::CLASS)) {
        let is_checked = is_scalar && text(&value).is_some_and(|text| !text.is_empty());
        Some(if is_checked { "1" } else { "0" }.into())
    } else if value.is_null() {
        Some(Value::Null)
    } else if is_scalar {
        value.to_php_string().map(Value::String)
    } else {
        None
    };
    write(field, "data", value)?;
    write(field, "updated", true.into())?;
    stored.map_or(Ok(()), |stored| write(field, "value", stored))
}

/// Declares the methods of the fields and of their entities, one time for the
/// process.
pub(crate) fn register() {
    declare_class(META_FIELD);
    for owner in Owner::ALL {
        let (class, property) = owner.field();
        for (name, property) in [
            ("getId", "id"),
            ("getType", "type"),
            ("isRequired", "required"),
            ("isVisible", "visible"),
            ("getConstraints", "constraints"),
            ("getOptions", "options"),
            ("getOrder", "order"),
            ("getSection", "section"),
            ("getFormTheme", "formTheme"),
            ("getViewTheme", "viewTheme"),
            ("getEntity", property),
        ] {
            getter(class, name, property);
        }
        let get_name = method(|this, _| name(this).map(Value::from));
        register_method(class, "getName", get_name);
        let get_label = method(|this, _| label(this).map(Value::from));
        register_method(class, "getLabel", get_label);
        register_method(class, "getValue", method(|this, _| value(this)));
        let set = void_method(|this, call| set_value(this, call.argument(0)));
        register_method(class, "setValue", set);
        let is_defined = method(|this, _| Ok(Value::Bool(!read(this, "type")?.is_null())));
        register_method(class, "isDefined", is_defined);
        let merge = method(|this, call| {
            define(this, &entity(call)?)?;
            Ok(Value::Object(this.clone()))
        });
        register_method(class, "merge", merge);
        let clone = void_method(|this, _| write(this, "id", Value::Null));
        register_method(class, "__clone", clone);

        let get_field = method(|this, call| {
            let name = text(&call.argument(0)).unwrap_or_default();
            Ok(field(this, &name)?.map_or(Value::Null, Value::Object))
        });
        register_method(owner.class(), "getMetaField", get_field);
    }
}
