//! `src/Form/UserPreferencesForm.php`, `src/Form/Type/UserPreferenceType.php`,
//! `UserPreferencesCollectionType.php` and the types of the settings of a
//! user.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, collection_type, hidden_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::php::clone_object;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

use super::fields::{SimpleType, YES_NO_TYPE};
use super::set_defaults;
use crate::doctrine::entity::{collection_items, read, read_text, text};
use crate::doctrine::mapping::{USER, USER_PREFERENCE};

/// `UserPreferencesForm::class`.
pub const USER_PREFERENCES_FORM: &str = "App\\Form\\UserPreferencesForm";
/// `UserPreferencesCollectionType::class`.
const COLLECTION_TYPE: &str = "App\\Form\\Type\\UserPreferencesCollectionType";
/// `UserPreferenceType::class`.
const USER_PREFERENCE_TYPE: &str = "App\\Form\\Type\\UserPreferenceType";
/// `FirstWeekDayType::class`.
pub const FIRST_WEEKDAY_TYPE: &str = "App\\Form\\Type\\FirstWeekDayType";
/// `SkinType::class`.
pub const SKIN_TYPE: &str = "App\\Form\\Type\\SkinType";
/// `InitialViewType::class`.
pub const INITIAL_VIEW_TYPE: &str = "App\\Form\\Type\\InitialViewType";
/// `FavoriteMenuType::class`.
pub const FAVORITE_MENU_TYPE: &str = "App\\Form\\Type\\FavoriteMenuType";

/// `FirstWeekDayType::CHOICES`.
pub const FIRST_WEEKDAYS: [(&str, &str); 2] = [("Monday", "monday"), ("Sunday", "sunday")];
/// `SkinType::CHOICES`.
pub const SKINS: [(&str, &str); 3] = [
    ("automatic", "auto"),
    ("skin.light", "default"),
    ("skin.dark", "dark"),
];

/// The types of this file.
pub fn types() -> Vec<FormTypeRef> {
    vec![
        Arc::new(UserPreferencesForm),
        Arc::new(UserPreferencesCollectionType),
        Arc::new(UserPreferenceType),
        Arc::new(FavoriteMenuType),
        Arc::new(SimpleType {
            class: FIRST_WEEKDAY_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                php_array![
                    "multiple" => false,
                    "choices" => choices(&FIRST_WEEKDAYS),
                    "label" => "first_weekday",
                    "translation_domain" => "system-configuration",
                    "search" => false,
                ]
            },
        }),
        Arc::new(SimpleType {
            class: SKIN_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                php_array![
                    "label" => "skin",
                    "search" => false,
                    "required" => true,
                    "choices" => choices(&SKINS),
                ]
            },
        }),
        // The controller gives the pages of the menu.
        Arc::new(SimpleType {
            class: INITIAL_VIEW_TYPE,
            parent: choice_type::CLASS,
            defaults: || php_array!["required" => true],
        }),
    ]
}

/// The option `choices` for names and values.
pub(super) fn choices(pairs: &[(&'static str, &'static str)]) -> PhpArray {
    let mut choices = PhpArray::new();
    for (name, value) in pairs {
        choices.insert(*name, (*value).into());
    }
    choices
}

/// `UserPreferencesForm`.
#[derive(Debug)]
struct UserPreferencesForm;

impl FormTypeInterface for UserPreferencesForm {
    fn class(&self) -> &'static str {
        USER_PREFERENCES_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        builder.add("preferences".into(), Some(COLLECTION_TYPE), PhpArray::new())?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", USER.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_user_preferences".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserPreferencesCollectionType`: copies of the preferences that have a
/// field, by their names.
#[derive(Debug)]
struct UserPreferencesCollectionType;

impl FormTypeInterface for UserPreferencesCollectionType {
    fn class(&self) -> &'static str {
        COLLECTION_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(collection_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let copy = form_event::listener(|event| {
            let mut copies = PhpArray::new();
            for preference in collection_items(event.get_data())? {
                if !read(&preference, "type")?.is_null() {
                    let name = read_text(&preference, "name")?;
                    copies.insert(name.as_str(), clone_object(&Value::Object(preference))?);
                }
            }
            event.set_data(Value::Object(ArrayCollectionObject::new(copies)))
        });
        // Before the listener of the preferences.
        builder.add_event_listener(form_events::PRE_SET_DATA, copy, 100)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("entry_type", USER_PREFERENCE_TYPE.into()),
                ("entry_options", php_array!["label" => false].into()),
                ("allow_add", false.into()),
                ("allow_delete", false.into()),
                ("label", false.into()),
                ("delete_empty", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserPreferenceType`: the field that a preference asks for.
#[derive(Debug)]
struct UserPreferenceType;

impl FormTypeInterface for UserPreferenceType {
    fn class(&self) -> &'static str {
        USER_PREFERENCE_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let show = form_event::listener(|event| {
            let Some(preference) = event.get_data().as_object().cloned() else {
                return Ok(());
            };
            let array = |name| match read(&preference, name)? {
                Value::Array(values) => Ok::<_, Error>(values),
                _ => Ok(PhpArray::new()),
            };
            let mut own = array("options")?;
            let mut constraints = array("constraints")?;
            let class = read_text(&preference, "type")?;
            let is_box = matches!(class.as_str(), checkbox_type::CLASS | YES_NO_TYPE);
            let required = own.remove(&"required".into());
            let is_required = !is_box && required.is_none_or(|value| value.is_truthy());
            // Nobody can leave out the field in a request.
            if is_required {
                let not_null: Arc<dyn Constraint> = Arc::new(NotNull::default_constraint());
                if let Value::Array(added) = ConstraintObject::list(&[not_null]) {
                    let all = constraints.values().chain(added.values()).cloned();
                    constraints = PhpArray::list(all);
                }
            }
            let is_enabled = read(&preference, "enabled")?.is_truthy();
            let mut options = php_array![
                "label" => read(&preference, "name")?,
                "constraints" => constraints,
                "required" => is_required,
                "disabled" => !is_enabled,
            ];
            for (name, value) in &own {
                options.insert(name.clone(), value.clone());
            }
            let class = if is_enabled {
                class.as_str()
            } else {
                hidden_type::CLASS
            };
            let form = event.get_form();
            form.add("value".into(), Some(class), &options)
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, show, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", USER_PREFERENCE.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `FavoriteMenuType`: pages, stored as one text with commas.
#[derive(Debug)]
struct FavoriteMenuType;

/// `StringToArrayTransformer::reverseTransform($value)`.
fn split(value: &Value) -> PhpArray {
    let value = text(value).unwrap_or_default();
    let mut names: Vec<&str> = Vec::new();
    for name in value.split(',').map(str::trim) {
        if !matches!(name, "" | "0") && !names.contains(&name) {
            names.push(name);
        }
    }
    PhpArray::list(names.into_iter().map(Value::from))
}

/// `StringToArrayTransformer::transform($value)`.
fn join(value: &Value) -> Value {
    let Value::Array(names) = value else {
        return "".into();
    };
    let names: Vec<_> = names.values().filter_map(text).collect();
    Value::String(PhpString::from(names.join(",")))
}

impl FormTypeInterface for FavoriteMenuType {
    fn class(&self) -> &'static str {
        FAVORITE_MENU_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |value: &Value| Ok(split(value).into()),
            |value: &Value| Ok(join(value)),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [("multiple", true.into()), ("required", true.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
