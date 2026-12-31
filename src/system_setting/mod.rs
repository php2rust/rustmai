//! `src/Form/Model/Configuration.php` and `SystemConfiguration.php`: the
//! settings that an administrator can change, and the field of each of them.

mod sections;

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::extension::core::types::{checkbox_type, hidden_type};
use symfony_validator::constraint::Constraint;
use symfony_validator::validator::ConstraintObject;

pub use self::sections::sections;
use crate::configuration::SystemConfiguration;
use crate::form::fields::YES_NO_TYPE;
use crate::form::multi_update::values;
use crate::twig::object::view_object;

/// The translation domain of the texts of most settings.
const DOMAIN: &str = "system-configuration";

/// `Configuration`: a setting and its field. Its text is in the translation
/// domain `system-configuration`.
pub struct Setting {
    name: &'static str,
    label: &'static str,
    domain: &'static str,
    /// The form type.
    class: &'static str,
    /// The options that replace those of [`Setting::object`].
    options: PhpArray,
    constraints: Vec<Arc<dyn Constraint>>,
    /// The value when the configuration has none.
    default: Value,
    is_enabled: bool,
}

impl Setting {
    /// A setting whose name is the text of the field.
    pub fn new(name: &'static str, class: &'static str) -> Self {
        Self {
            name,
            label: name,
            domain: DOMAIN,
            class,
            options: PhpArray::new(),
            constraints: Vec::new(),
            default: Value::Null,
            is_enabled: true,
        }
    }

    /// `setLabel($label)`, for a text of the domain of the settings.
    #[must_use]
    pub fn label(self, label: &'static str) -> Self {
        Self { label, ..self }
    }

    /// `setLabel($label)`, for a text of the domain `messages`.
    #[must_use]
    pub fn message(self, label: &'static str) -> Self {
        let domain = "messages";
        Self {
            label,
            domain,
            ..self
        }
    }

    /// `setTranslationDomain($domain)`.
    #[must_use]
    pub fn domain(self, domain: &'static str) -> Self {
        Self { domain, ..self }
    }

    /// Adds to `setOptions($options)`.
    #[must_use]
    pub fn option(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.options.insert(name, value.into());
        self
    }

    /// `setRequired(false)`.
    #[must_use]
    pub fn optional(self) -> Self {
        self.option("required", false)
    }

    /// Adds to `setConstraints($constraints)`.
    #[must_use]
    pub fn rule(mut self, constraint: impl Constraint + 'static) -> Self {
        self.constraints.push(Arc::new(constraint));
        self
    }

    /// `setValue($value)`.
    #[must_use]
    pub fn default(self, value: impl Into<Value>) -> Self {
        Self {
            default: value.into(),
            ..self
        }
    }

    /// `setEnabled($enabled)`.
    #[must_use]
    pub fn enabled_if(self, is_enabled: bool) -> Self {
        Self { is_enabled, ..self }
    }

    /// The object of the form with the value of the configuration. The class
    /// and the options are those of the field.
    fn object(&self, configuration: &SystemConfiguration) -> Value {
        let is_switch = matches!(self.class, YES_NO_TYPE | checkbox_type::CLASS);
        let value = match configuration.find(self.name) {
            Value::Null => self.default.clone(),
            value if is_switch => value.is_truthy().into(),
            value => value,
        };
        let mut options = php_array![
            "label" => self.label,
            "constraints" => ConstraintObject::list(&self.constraints),
            "required" => !is_switch,
            "disabled" => !self.is_enabled,
            "translation_domain" => self.domain,
        ];
        for (name, option) in &self.options {
            options.insert(name.clone(), option.clone());
        }
        let class = if self.is_enabled {
            self.class
        } else {
            hidden_type::CLASS
        };
        StdClass::object(php_array![
            "name" => self.name,
            "value" => value,
            "type" => class,
            "options" => options,
            "formTheme" => Value::Null,
        ])
    }
}

/// `SystemConfiguration`: the settings of one form.
pub struct Section {
    pub name: &'static str,
    /// The title and its translation domain.
    title: (&'static str, &'static str),
    pub settings: Vec<Setting>,
}

impl Section {
    /// `new SystemConfiguration($section)`.
    pub fn new(name: &'static str, settings: Vec<Setting>) -> Self {
        Self {
            name,
            title: (name, DOMAIN),
            settings,
        }
    }

    /// `setTranslation($translation)`, for a text of the domain `messages`.
    #[must_use]
    pub fn titled(self, title: &'static str) -> Self {
        self.titled_in(title, "messages")
    }

    /// `setTranslation($translation)` and `setTranslationDomain($domain)`.
    #[must_use]
    pub fn titled_in(self, title: &'static str, domain: &'static str) -> Self {
        Self {
            title: (title, domain),
            ..self
        }
    }

    /// The data of the form with the values of the configuration.
    pub fn data(&self, configuration: &SystemConfiguration) -> Value {
        let settings = self.settings.iter();
        let settings = settings.map(|setting| setting.object(configuration));
        StdClass::object(php_array!["configuration" => PhpArray::list(settings)])
    }

    /// The names of the settings and the values that the form gave to its
    /// data. The form also sends the names, but only the order counts here:
    /// a request cannot change another setting.
    pub fn sent(&self, data: &Value) -> Vec<(&'static str, Value)> {
        let get = |object: &Value, name: &str| {
            let value = values(object).get(&Key::from(name)).cloned();
            value.unwrap_or_default()
        };
        let Value::Array(sent) = get(data, "configuration") else {
            return Vec::new();
        };
        let sent = sent.values().map(|setting| get(setting, "value"));
        let names = self.settings.iter().map(|setting| setting.name);
        names.zip(sent).collect()
    }

    /// The object of the template.
    pub fn model(&self) -> Value {
        let (title, domain) = self.title;
        view_object(
            "App\\Form\\Model\\SystemConfiguration",
            [
                ("getSection", self.name.into()),
                ("getTranslation", title.into()),
                ("getTranslationDomain", domain.into()),
            ],
        )
    }
}
