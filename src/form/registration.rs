//! `src/Form/SelfRegistrationForm.php`: a guest makes an account.

use std::any::Any;

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{email_type, password_type, repeated_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::set_defaults;
use crate::doctrine::mapping::USER;

/// `SelfRegistrationForm::class`.
pub const SELF_REGISTRATION_FORM: &str = "App\\Form\\SelfRegistrationForm";

/// `SelfRegistrationForm`.
pub(super) struct SelfRegistrationForm;

impl FormTypeInterface for SelfRegistrationForm {
    fn class(&self) -> &'static str {
        SELF_REGISTRATION_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let email = php_array!["label" => "email"];
        builder.add("email".into(), Some(email_type::CLASS), email)?;
        let username = php_array!["label" => "Username", "translation_domain" => "TablerBundle"];
        builder.add("username".into(), None, username)?;
        let password = php_array![
            "type" => password_type::CLASS,
            "options" => php_array!["attr" => php_array!["autocomplete" => "new-password"]],
            "first_options" => php_array!["label" => "password"],
            "second_options" => php_array!["label" => "password_repeat"],
            "invalid_message" => "The entered passwords don't match.",
        ];
        builder.add("plainPassword".into(), Some(repeated_type::CLASS), password)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", USER.into()),
                ("csrf_token_id", "registration".into()),
            ],
        )
    }

    fn get_block_prefix(&self) -> String {
        "user_registration".to_owned()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
