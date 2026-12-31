//! `Reporting/ProjectContextForm.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::period::MONTH_PICKER_TYPE;
use kimai_rs::form::project_reporting::add_project;
use kimai_rs::form::{FormContext, option, set_defaults};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

/// `ProjectContextForm::class`.
pub(crate) const CONTEXT_FORM: &str =
    "KimaiPlugin\\ProjectContextReportBundle\\Reporting\\ProjectContextForm";

pub(crate) struct ContextForm(pub(crate) Arc<FormContext>);

impl FormTypeInterface for ContextForm {
    fn class(&self) -> &'static str {
        CONTEXT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        add_project(&self.0, builder)?;
        let month = php_array![
            "required" => false,
            "label" => false,
            "view_timezone" => option(options, "timezone"),
            "model_timezone" => option(options, "timezone"),
        ];
        builder.add("month".into(), Some(MONTH_PICKER_TYPE), month)?;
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
