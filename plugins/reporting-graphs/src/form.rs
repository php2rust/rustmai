//! `Form/`: the forms above the reports, and the period in the form of the
//! report about a project.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::date_time_factory::modify;
use kimai_rs::form::date_range::{DATE_RANGE_TYPE, DateRange, link_text};
use kimai_rs::form::entity::TEAM_TYPE;
use kimai_rs::form::project_reporting::PROJECT_DETAILS_FORM;
use kimai_rs::form::reporting::REPORT_SUM_TYPE;
use kimai_rs::form::select::PROJECT_TYPE;
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, define, is_on, option, set_defaults};
use kimai_rs::repository::team;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, date_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::{DefaultValue, OptionsResolver};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::DOMAIN;
use crate::period::{DATE_RANGE, DAY, quarter_number, quarter_start};
use crate::summary::Grouping;

/// `QuarterPickerType::class`.
const QUARTER_PICKER_TYPE: &str = "KimaiPlugin\\ReportingGraphsBundle\\Form\\QuarterPickerType";
/// `QuarterByUserForm::class`.
pub(crate) const QUARTER_BY_USER_FORM: &str =
    "KimaiPlugin\\ReportingGraphsBundle\\Form\\QuarterByUserForm";
/// `PeriodByUserForm::class`.
pub(crate) const PERIOD_BY_USER_FORM: &str =
    "KimaiPlugin\\ReportingGraphsBundle\\Form\\PeriodByUserForm";
/// `QuarterlyUserListForm::class`.
pub(crate) const QUARTERLY_USER_LIST_FORM: &str =
    "KimaiPlugin\\ReportingGraphsBundle\\Form\\QuarterlyUserListForm";
/// `SummaryForm::class`.
pub(crate) const SUMMARY_FORM: &str = "KimaiPlugin\\ReportingGraphsBundle\\Form\\SummaryForm";

/// The quarters in the menu.
const QUARTERS: usize = 12;

/// The types of this file.
pub(crate) fn types(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    let mut types: Vec<Arc<dyn FormTypeInterface>> =
        vec![Arc::new(QuarterPicker(Arc::clone(context)))];
    for report in [
        Report::UserQuarter,
        Report::UserPeriod,
        Report::UsersQuarter,
        Report::Summary,
    ] {
        types.push(Arc::new(ReportForm {
            context: Arc::clone(context),
            report,
        }));
    }
    types
}

/// `QuarterPickerType`.
struct QuarterPicker(Arc<FormContext>);

impl QuarterPicker {
    /// `describe($start)`.
    fn describe(&self, start: &DateTimeImmutable) -> Result<Value, Thrown> {
        let values = php_array![
            "%quarter%" => quarter_number(start),
            "%year%" => start.format("Y"),
        ];
        let translator = &self.0.translator;
        let label = translator.trans(Some(b"quarter.label"), &values, Some(DOMAIN), None)?;
        Ok(php_array!["date" => start.format(DAY), "label" => label].into())
    }

    /// `getRange($startDate)`.
    fn range(&self, start: &DateTimeImmutable) -> Result<PhpArray, Thrown> {
        let mut range = Vec::new();
        let mut quarter = quarter_start(start)?;
        for _ in 0..QUARTERS {
            range.push(self.describe(&quarter)?);
            quarter = modify(&quarter, "-3 months")?;
        }
        Ok(PhpArray::list(range))
    }
}

impl FormTypeInterface for QuarterPicker {
    fn class(&self) -> &'static str {
        QUARTER_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(date_type::CLASS.to_owned())
    }

    fn get_block_prefix(&self) -> String {
        "quarterpicker".to_owned()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let now = DateTime::object(self.0.dates.date("now")?);
        set_defaults(
            resolver,
            [
                ("widget", "single_text".into()),
                ("html5", false.into()),
                ("format", date_type::HTML5_FORMAT.into()),
                ("start_date", now.into()),
            ],
        )
    }

    fn build_view(
        &self,
        view: &FormViewRef,
        form: &FormRef,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let start = date_of(&option(options, "start_date"));
        let start = start.map_or_else(|| self.0.dates.date("now"), Ok)?;
        let date = date_of(&form.get_data()?).unwrap_or_else(|| start.clone());
        let quarter = quarter_start(&date)?;
        view.set_var("quarter", self.describe(&quarter)?);
        view.set_var("previous", self.describe(&modify(&quarter, "-3 months")?)?);
        view.set_var("next", self.describe(&modify(&quarter, "+3 months")?)?);
        view.set_var("range", self.range(&start)?.into());
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A report with a form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Report {
    UserQuarter,
    UserPeriod,
    UsersQuarter,
    Summary,
}

struct ReportForm {
    context: Arc<FormContext>,
    report: Report,
}

/// `getGroupChoices($includeUser)`.
fn groupings(includes_user: bool) -> PhpArray {
    let groupings = Grouping::ALL.into_iter();
    let groupings = groupings.filter(|grouping| includes_user || *grouping != Grouping::User);
    let choices = groupings.map(|grouping| {
        let name = grouping.name();
        (format!("summary.group_by.{name}"), Value::from(name))
    });
    choices.collect()
}

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        match self.report {
            Report::UserQuarter => QUARTER_BY_USER_FORM,
            Report::UserPeriod => PERIOD_BY_USER_FORM,
            Report::UsersQuarter => QUARTERLY_USER_LIST_FORM,
            Report::Summary => SUMMARY_FORM,
        }
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        if matches!(self.report, Report::UserPeriod | Report::Summary) {
            let range = php_array!["label" => false, "required" => false, "allow_empty" => true];
            builder.add(DATE_RANGE.into(), Some(DATE_RANGE_TYPE), range)?;
        } else {
            let quarter = php_array![
                "model_timezone" => option(options, "timezone"),
                "view_timezone" => option(options, "timezone"),
                "start_date" => option(options, "start_date"),
            ];
            builder.add("date".into(), Some(QUARTER_PICKER_TYPE), quarter)?;
        }
        if self.report == Report::UsersQuarter {
            let one = php_array!["multiple" => false, "required" => false, "width" => false];
            // `ToolbarHelper::cleanupForm()`.
            if team::exist(self.context.database.manager()?)? {
                builder.add("team".into(), Some(TEAM_TYPE), one.clone())?;
            }
            builder.add("project".into(), Some(PROJECT_TYPE), one)?;
        }
        let includes_user = is_on(options, "include_user");
        if includes_user {
            let mut user = php_array![
                "width" => false,
                "include_current_user_if_system_account" => true,
            ];
            if self.report == Report::Summary {
                user.insert("label", false.into());
                user.insert("required", false.into());
                user.insert("placeholder", "summary.all_users".into());
            }
            builder.add("user".into(), Some(USER_TYPE), user)?;
        }
        if self.report == Report::Summary {
            let grouping = php_array![
                "label" => false,
                "required" => true,
                "placeholder" => false,
                "choices" => groupings(includes_user),
                "choice_translation_domain" => DOMAIN,
            ];
            builder.add("groupBy".into(), Some(choice_type::CLASS), grouping)?;
        } else {
            builder.add("sumType".into(), Some(REPORT_SUM_TYPE), PhpArray::new())?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "include_user", &["bool"], false)?;
        if self.report == Report::Summary {
            let domain = DefaultValue::from(Value::from(DOMAIN));
            set_defaults(resolver, [("translation_domain", domain)])?;
        }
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

/// `ProjectDetailsPeriodExtension`: the period in the form of the report about
/// a project.
pub(crate) struct ProjectPeriod;

impl FormTypeExtensionInterface for ProjectPeriod {
    fn get_extended_types(&self) -> Vec<String> {
        vec![PROJECT_DETAILS_FORM.to_owned()]
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let range = php_array![
            "mapped" => false,
            "required" => false,
            "label" => false,
            "allow_empty" => true,
            "block_prefix" => "reporting_graphs_project_period",
        ];
        builder.add(DATE_RANGE.into(), Some(DATE_RANGE_TYPE), range)?;
        Ok(())
    }

    /// The script gets the period, and knows if it is that of the project.
    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let Some(view) = view.offset_get(DATE_RANGE) else {
            return Ok(());
        };
        let field = form.get(DATE_RANGE)?;
        let query = match DateRange::of(&field.get_data()?) {
            Some(DateRange {
                begin: Some(begin),
                end: Some(end),
            }) => link_text(&begin, &end),
            _ => String::new(),
        };
        view.set_var("period_query", query.into());
        view.set_var("period_is_default", (!field.is_submitted()).into());
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\ReportingGraphsBundle\\Form\\ProjectDetailsPeriodExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
