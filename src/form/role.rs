//! `src/Form/RoleType.php`: the form for a new role.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::validator::ConstraintObject;

use super::set_defaults;
use crate::doctrine::mapping::ROLE;
use crate::validator::role::RoleName;

/// `RoleType::class`.
pub const ROLE_TYPE: &str = "App\\Form\\RoleType";

/// `RoleType`.
pub(super) struct RoleType;

/// The nearest name that a role can have, to help the user.
pub fn role_name(text: &str) -> String {
    let letters = text.split(|character: char| !character.is_ascii_alphabetic());
    let words: Vec<_> = letters.filter(|word| !word.is_empty()).collect();
    words.join("_").to_ascii_uppercase()
}

/// The value of the field with such a name.
fn corrected(value: &Value) -> Value {
    match value {
        Value::String(name) => role_name(&name.to_string_lossy()).into(),
        other => other.clone(),
    }
}

impl FormTypeInterface for RoleType {
    fn class(&self) -> &'static str {
        ROLE_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let not_blank = NotBlank::new(NotBlankOptions::default());
        let constraints = ConstraintObject::list(&[
            Arc::new(not_blank) as Arc<dyn Constraint>,
            Arc::new(RoleName::new()),
        ]);
        let options = php_array![
            "label" => "name",
            "help" => "Allowed character: A-Z and _",
            "constraints" => constraints,
            "attr" => php_array!["maxlength" => 50],
        ];
        builder.add("name".into(), Some(text_type::CLASS), options)?;
        let name = builder.get("name")?;
        let shown =
            CallbackTransformer::new(|value| Ok(corrected(value)), |value| Ok(value.clone()));
        name.add_view_transformer(Arc::new(shown), false)?;
        let sent =
            CallbackTransformer::new(|value| Ok(value.clone()), |value| Ok(corrected(value)));
        name.add_model_transformer(Arc::new(sent), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array![
            "data-form-event" => "kimai.userRoleUpdate",
            "data-msg-success" => "action.update.success",
            "data-msg-error" => "action.update.error",
        ];
        set_defaults(
            resolver,
            [
                ("data_class", ROLE.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_role".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
