//! `Form/RemoteWorkForm.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::fields::{DATE_PICKER_TYPE, YES_NO_TYPE};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{define, option, set_defaults, text_option};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

use crate::entity::REMOTE_WORK;

/// `RemoteWorkForm::class`.
pub(crate) const FORM: &str = "KimaiPlugin\\RemoteWorkBundle\\Form\\RemoteWorkForm";
/// The options.
pub(crate) const INCLUDE_USER: &str = "include_user";
pub(crate) const IS_EDIT: &str = "is_edit";
pub(crate) const YEAR: &str = "year";

pub(crate) struct RemoteWorkForm;

impl FormTypeInterface for RemoteWorkForm {
    fn class(&self) -> &'static str {
        FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let is_on = |name| option(options, name).is_truthy();
        if !is_on(IS_EDIT) {
            let year = text_option(options, YEAR);
            let days = |label| {
                php_array![
                    "label" => label,
                    "min_day" => format!("{year}-01-01"),
                    "max_day" => format!("{year}-12-31"),
                ]
            };
            let mut first = days("date");
            let is_set: Arc<dyn Constraint> = Arc::new(NotNull::default_constraint());
            first.insert("constraints", ConstraintObject::list(&[is_set]));
            let mut last = days("end");
            last.insert("required", false.into());
            let half_day = php_array!["label" => "day_half"];
            builder.add("date".into(), Some(DATE_PICKER_TYPE), first)?;
            builder.add("end".into(), Some(DATE_PICKER_TYPE), last)?;
            builder.add("halfDay".into(), Some(YES_NO_TYPE), half_day)?;
            if is_on(INCLUDE_USER) {
                builder.add("user".into(), Some(USER_TYPE), PhpArray::new())?;
            }
        }
        let comment = php_array![
            "required" => false,
            "label" => "comment",
            "attr" => php_array!["maxlength" => 250],
        ];
        builder.add("comment".into(), Some(text_type::CLASS), comment)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array![
            "data-form-event" => "kimai.remoteWork",
            "data-msg-success" => "action.update.success",
            "data-msg-error" => "action.update.error",
        ];
        set_defaults(
            resolver,
            [
                ("data_class", REMOTE_WORK.into()),
                ("csrf_protection", false.into()),
                ("method", "POST".into()),
                ("attr", Value::Array(attributes).into()),
            ],
        )?;
        define(resolver, INCLUDE_USER, &["bool"], false)?;
        define(resolver, IS_EDIT, &["bool"], false)?;
        define(resolver, YEAR, &["string"], "")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
