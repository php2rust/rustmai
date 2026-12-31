//! `Form/WeeklyTargetsForm.php`.

use std::any::Any;

use kimai_rs::form::period::WEEK_PICKER_TYPE;
use kimai_rs::form::{option, set_defaults};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

/// `WeeklyTargetsForm::class`.
pub(crate) const WEEK_FORM: &str = "KimaiPlugin\\WeeklyTargetsBundle\\Form\\WeeklyTargetsForm";

pub(crate) struct WeekForm;

impl FormTypeInterface for WeekForm {
    fn class(&self) -> &'static str {
        WEEK_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let week = php_array![
            "model_timezone" => option(options, "timezone"),
            "view_timezone" => option(options, "timezone"),
            "start_date" => option(options, "start_date"),
        ];
        builder.add("date".into(), Some(WEEK_PICKER_TYPE), week)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("timezone", Value::Null.into()),
                ("start_date", Value::Null.into()),
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
