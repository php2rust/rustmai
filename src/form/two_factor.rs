//! `src/Form/UserTwoFactorType.php` and `src/Form/Model/TotpActivation.php`:
//! the first code of an authenticator app.

use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{hidden_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use super::{define, option, set_defaults};
use crate::doctrine::entity::text;
use crate::security::two_factor::totp::check_code;

/// `UserTwoFactorType::class`.
pub const USER_TWO_FACTOR_TYPE: &str = "App\\Form\\UserTwoFactorType";
/// The option with the name of the user.
pub const USERNAME: &str = "username";
/// The option with the secret that the user does not have yet.
pub const SECRET: &str = "secret";

/// `new TotpActivation()`: the data of the form.
pub fn activation() -> Value {
    StdClass::object(php_array!["code" => Value::Null])
}

/// `UserTwoFactorType`.
pub(super) struct UserTwoFactorType(pub(super) PathBuf);

/// `validateCode()`: the code must be one of the app with this secret.
fn has_valid_code(data: PathBuf, username: String, secret: String) -> Callback {
    let target = CallbackTarget::closure(move |value, context, _| {
        let Some(code) = text(value) else {
            return Ok(());
        };
        if !check_code(&data, &username, &secret, &code).map_err(ValidatorError::from)? {
            context
                .build_violation("The given code is not the correct TOTP token.")?
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

impl FormTypeInterface for UserTwoFactorType {
    fn class(&self) -> &'static str {
        USER_TWO_FACTOR_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let setting = |name| text(&option(options, name)).unwrap_or_default();
        let constraints = ConstraintObject::list(&[
            Arc::new(NotBlank::new(NotBlankOptions::default())) as Arc<dyn Constraint>,
            Arc::new(has_valid_code(
                self.0.clone(),
                setting(USERNAME),
                setting(SECRET),
            )),
        ]);
        let code = php_array![
            "label" => "login.2fa_label",
            "required" => true,
            "constraints" => constraints,
        ];
        builder.add("code".into(), Some(text_type::CLASS), code)?;
        let enabled = php_array![
            "mapped" => false,
            "label" => false,
            "required" => true,
        ];
        builder.add("enabled".into(), Some(hidden_type::CLASS), enabled)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for name in [USERNAME, SECRET] {
            define(resolver, name, &["string"], "")?;
        }
        set_defaults(
            resolver,
            [
                ("data_class", StdClass::CLASS.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_user_2fa".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
