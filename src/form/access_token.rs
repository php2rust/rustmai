//! `src/Form/AccessTokenForm.php`.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThan;
use symfony_validator::validator::ConstraintObject;

use super::fields::DATE_PICKER_TYPE;
use super::{FormContext, define, option, set_defaults};
use crate::doctrine::mapping::ACCESS_TOKEN;

/// `AccessTokenForm::class`.
pub const ACCESS_TOKEN_FORM: &str = "App\\Form\\AccessTokenForm";

/// `AccessTokenForm`.
pub(super) struct AccessTokenForm(pub(super) Arc<FormContext>);

impl FormTypeInterface for AccessTokenForm {
    fn class(&self) -> &'static str {
        ACCESS_TOKEN_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let name = php_array!["required" => true];
        builder.add("name".into(), Some(text_type::CLASS), name)?;
        let first_day = option(options, "min_date");
        let is_later: Arc<dyn Constraint> = Arc::new(
            GreaterThan::new(ComparisonOptions {
                value: first_day.clone(),
                ..ComparisonOptions::default()
            })
            .map_err(|error| Error::php(error.to_thrown()))?,
        );
        let expires = php_array![
            "label" => "expires",
            "required" => false,
            "force_time" => "end",
            "min_day" => first_day,
            "constraints" => ConstraintObject::list(&[is_later]),
        ];
        builder.add("expiresAt".into(), Some(DATE_PICKER_TYPE), expires)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let today = self.0.dates.date("today")?;
        set_defaults(
            resolver,
            [
                ("data_class", ACCESS_TOKEN.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "access_token_form".into()),
                (
                    "attr",
                    php_array!["data-form-event" => "kimai.accessToken"].into(),
                ),
            ],
        )?;
        let today = DateTime::object(today);
        define(resolver, "min_date", &["DateTimeInterface"], today)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
