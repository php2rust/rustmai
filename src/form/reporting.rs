//! `src/Reporting/*/*Form.php` and `src/Form/Type/ReportSumType.php`: the
//! forms above the reports about users.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::{DefaultValue, OptionsResolver};

use super::entity::TEAM_TYPE;
use super::period::{MONTH_PICKER_TYPE, WEEK_PICKER_TYPE, YEAR_PICKER_TYPE};
use super::select::PROJECT_TYPE;
use super::user::USER_TYPE;
use super::{FormContext, VIEW_OTHER_RATES, define, is_on, option, set_defaults};
use crate::repository::team;

/// `WeekByUserForm::class`.
pub const WEEK_BY_USER_FORM: &str = "App\\Reporting\\WeekByUser\\WeekByUserForm";
/// `MonthByUserForm::class`.
pub const MONTH_BY_USER_FORM: &str = "App\\Reporting\\MonthByUser\\MonthByUserForm";
/// `YearByUserForm::class`.
pub const YEAR_BY_USER_FORM: &str = "App\\Reporting\\YearByUser\\YearByUserForm";
/// `WeeklyUserListForm::class`.
pub const WEEKLY_USER_LIST_FORM: &str = "App\\Reporting\\WeeklyUserList\\WeeklyUserListForm";
/// `MonthlyUserListForm::class`.
pub const MONTHLY_USER_LIST_FORM: &str = "App\\Reporting\\MonthlyUserList\\MonthlyUserListForm";
/// `YearlyUserListForm::class`.
pub const YEARLY_USER_LIST_FORM: &str = "App\\Reporting\\YearlyUserList\\YearlyUserListForm";
/// `ContractByUserForm::class`.
pub const CONTRACT_BY_USER_FORM: &str = "App\\Form\\ContractByUserForm";
/// `ReportSumType::class`.
pub(super) const REPORT_SUM_TYPE: &str = "App\\Form\\Type\\ReportSumType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    let forms = [
        (WEEK_BY_USER_FORM, WEEK_PICKER_TYPE, Subject::User),
        (MONTH_BY_USER_FORM, MONTH_PICKER_TYPE, Subject::User),
        (YEAR_BY_USER_FORM, YEAR_PICKER_TYPE, Subject::User),
        (WEEKLY_USER_LIST_FORM, WEEK_PICKER_TYPE, Subject::Users),
        (MONTHLY_USER_LIST_FORM, MONTH_PICKER_TYPE, Subject::Users),
        (YEARLY_USER_LIST_FORM, YEAR_PICKER_TYPE, Subject::Users),
        (CONTRACT_BY_USER_FORM, YEAR_PICKER_TYPE, Subject::Contract),
    ];
    let forms = forms.map(|(class, picker, subject)| -> FormTypeRef {
        Arc::new(ReportForm {
            context: Arc::clone(context),
            class,
            picker,
            subject,
        })
    });
    let sum: FormTypeRef = Arc::new(ReportSumType(Arc::clone(context)));
    forms.into_iter().chain([sum]).collect()
}

/// What a form is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// A report about one user.
    User,
    /// A report about more than one user.
    Users,
    /// The working times of a user, which have no sums.
    Contract,
}

/// A form with a period, and with a user or the search for some users.
struct ReportForm {
    context: Arc<FormContext>,
    class: &'static str,
    picker: &'static str,
    subject: Subject,
}

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let period = php_array![
            "model_timezone" => option(options, "timezone"),
            "view_timezone" => option(options, "timezone"),
            "start_date" => option(options, "start_date"),
        ];
        builder.add("date".into(), Some(self.picker), period)?;
        if self.subject == Subject::Users {
            let one = php_array!["multiple" => false, "required" => false, "width" => false];
            // `ToolbarHelper::cleanupForm()`.
            if team::exist(self.context.database.manager()?)? {
                builder.add("team".into(), Some(TEAM_TYPE), one.clone())?;
            }
            builder.add("project".into(), Some(PROJECT_TYPE), one)?;
        } else if is_on(options, "include_user") {
            let user = php_array![
                "width" => false,
                "include_current_user_if_system_account" => true,
            ];
            builder.add("user".into(), Some(USER_TYPE), user)?;
        }
        if self.subject != Subject::Contract {
            builder.add("sumType".into(), Some(REPORT_SUM_TYPE), PhpArray::new())?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "include_user", &["bool"], false)?;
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

/// `ReportSumType`: what the report sums up.
struct ReportSumType(Arc<FormContext>);

impl FormTypeInterface for ReportSumType {
    fn class(&self) -> &'static str {
        REPORT_SUM_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut choices = php_array!["duration" => "duration"];
        if self.0.permissions.contains(&VIEW_OTHER_RATES) {
            choices.insert("revenue", "rate".into());
            choices.insert("costs", "internalRate".into());
        }
        set_defaults(
            resolver,
            [
                ("required", true.into()),
                ("multiple", false.into()),
                ("expanded", true.into()),
                ("choices", DefaultValue::from(choices)),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
