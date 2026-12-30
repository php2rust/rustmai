//! `src/Form/SystemConfigurationForm.php` and
//! `src/Form/Type/SystemConfigurationType.php`: the form for a section of the
//! system settings.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{collection_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::multi_update::values;
use super::{option, set_defaults, text_option};

/// `SystemConfigurationForm::class`.
pub const SYSTEM_CONFIGURATION_FORM: &str = "App\\Form\\SystemConfigurationForm";
/// `SystemConfigurationType::class`.
const SYSTEM_CONFIGURATION_TYPE: &str = "App\\Form\\Type\\SystemConfigurationType";

/// The types of this file.
pub fn types() -> Vec<FormTypeRef> {
    vec![
        Arc::new(SystemConfigurationForm),
        Arc::new(SystemConfigurationType),
    ]
}

/// `SystemConfigurationForm`.
#[derive(Debug)]
struct SystemConfigurationForm;

impl FormTypeInterface for SystemConfigurationForm {
    fn class(&self) -> &'static str {
        SYSTEM_CONFIGURATION_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let options = php_array![
            "entry_type" => SYSTEM_CONFIGURATION_TYPE,
            "entry_options" => php_array!["label" => false],
            "allow_add" => false,
            "allow_delete" => false,
            "label" => false,
        ];
        builder.add(
            "configuration".into(),
            Some(collection_type::CLASS),
            options,
        )?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        // The scripts of the application listen for this name.
        let attributes = php_array!["data-form-event" => "kimai.systemConfigUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", StdClass::CLASS.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_system_configurations".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `SystemConfigurationType`: the field that a setting asks for.
#[derive(Debug)]
struct SystemConfigurationType;

impl FormTypeInterface for SystemConfigurationType {
    fn class(&self) -> &'static str {
        SYSTEM_CONFIGURATION_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let show = form_event::listener(|event| {
            let setting = values(event.get_data());
            let Value::Array(options) = option(&setting, "options") else {
                return Ok(());
            };
            let class = text_option(&setting, "type");
            event.get_form().add("value".into(), Some(&class), &options)
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, show, 0)?;
        builder.add("name".into(), Some(hidden_type::CLASS), PhpArray::new())?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", StdClass::CLASS.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
