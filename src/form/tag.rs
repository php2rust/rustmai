//! `src/Form/TagEditForm.php`: the form for a tag.

use std::any::Any;

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::entity::COLOR_CHOICE_TYPE;
use super::fields::YES_NO_TYPE;
use super::set_defaults;
use crate::doctrine::mapping::TAG;

/// `TagEditForm::class`.
pub const TAG_EDIT_FORM: &str = "App\\Form\\TagEditForm";

/// `TagEditForm`.
pub(super) struct TagEditForm;

impl FormTypeInterface for TagEditForm {
    fn class(&self) -> &'static str {
        TAG_EDIT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let name = php_array![
            "label" => "name",
            "attr" => php_array!["autofocus" => "autofocus"],
        ];
        builder.add("name".into(), Some(text_type::CLASS), name)?;
        let visible = php_array!["label" => "visible", "help" => "help.visible"];
        builder.add("visible".into(), Some(YES_NO_TYPE), visible)?;
        let color = php_array!["required" => false];
        builder.add("color".into(), Some(COLOR_CHOICE_TYPE), color)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.tagUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", TAG.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "tags_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
