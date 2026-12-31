//! `Report/RunningBalanceReportForm.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::select::PROJECT_TYPE;
use kimai_rs::form::{FormContext, query, set_defaults};
use kimai_rs::repository::choices::projects;
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

/// `RunningBalanceReportForm::class`.
pub(crate) const REPORT_FORM: &str =
    "KimaiPlugin\\RunningBalanceBundle\\Report\\RunningBalanceReportForm";

/// `RunningBalanceReportForm`.
pub(crate) struct ReportForm(pub(crate) Arc<FormContext>);

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        REPORT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let choices = query(&self.0, |context| {
            let manager = context.database.manager()?;
            projects(manager, &context.viewer, &[], &[], None, None)
        });
        let project = php_array![
            "ignore_date" => true,
            "required" => false,
            "width" => false,
            "query_builder" => choices,
        ];
        builder.add("project".into(), Some(PROJECT_TYPE), project)?;
        let steps = php_array![
            "label" => "timeResolution",
            "choices" => php_array!["monthly" => 0, "daily" => 1],
        ];
        builder.add("timeResolution".into(), Some(choice_type::CLASS), steps)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [("csrf_protection", false.into()), ("method", "GET".into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
