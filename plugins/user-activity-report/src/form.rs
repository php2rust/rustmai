//! `Form/MonthlyUserListFormWithDecimalOption.php`.

use std::any::Any;

use kimai_rs::form::entity::TEAM_TYPE;
use kimai_rs::form::period::MONTH_PICKER_TYPE;
use kimai_rs::form::reporting::REPORT_SUM_TYPE;
use kimai_rs::form::select::PROJECT_TYPE;
use kimai_rs::form::{option, set_defaults};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

/// `MonthlyUserListFormWithDecimalOption::class`.
pub(crate) const REPORT_FORM: &str =
    "KimaiPlugin\\UserActivityReportBundle\\Form\\MonthlyUserListFormWithDecimalOption";

pub(crate) struct ReportForm;

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        REPORT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let month = php_array![
            "model_timezone" => option(options, "timezone"),
            "view_timezone" => option(options, "timezone"),
            "start_date" => option(options, "start_date"),
        ];
        builder.add("date".into(), Some(MONTH_PICKER_TYPE), month)?;
        let one = php_array!["multiple" => false, "required" => false, "width" => false];
        builder.add("team".into(), Some(TEAM_TYPE), one.clone())?;
        builder.add("project".into(), Some(PROJECT_TYPE), one)?;
        builder.add("sumType".into(), Some(REPORT_SUM_TYPE), PhpArray::new())?;
        let formats = php_array![
            "choices" => php_array![
                "report_user_activity.time_format_standard" => false,
                "report_user_activity.time_format_decimal" => true,
            ],
            "required" => true,
            "expanded" => true,
            "label" => "report_user_activity.time_format",
            "translation_domain" => "reporting",
        ];
        builder.add("decimal".into(), Some(choice_type::CLASS), formats)?;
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
