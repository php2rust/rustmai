//! `src/Reporting/Project*/Project*Form.php` and
//! `src/Reporting/CustomerMonthlyProjects/CustomerMonthlyProjectsForm.php`:
//! the forms above the reports about projects and customers.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::fields::DATE_PICKER_TYPE;
use super::period::MONTH_PICKER_TYPE;
use super::reporting::REPORT_SUM_TYPE;
use super::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use super::toolbar::submitted_ids;
use super::{FormContext, option, query, set_defaults};
use crate::repository::choices;

/// `ProjectDateRangeForm::class`.
pub const PROJECT_DATE_RANGE_FORM: &str = "App\\Reporting\\ProjectDateRange\\ProjectDateRangeForm";
/// `ProjectDetailsForm::class`.
pub const PROJECT_DETAILS_FORM: &str = "App\\Reporting\\ProjectDetails\\ProjectDetailsForm";
/// `ProjectInactiveForm::class`.
pub const PROJECT_INACTIVE_FORM: &str = "App\\Reporting\\ProjectInactive\\ProjectInactiveForm";
/// `ProjectViewForm::class`.
pub const PROJECT_VIEW_FORM: &str = "App\\Reporting\\ProjectView\\ProjectViewForm";
/// `CustomerMonthlyProjectsForm::class`.
pub const CUSTOMER_PROJECTS_FORM: &str =
    "App\\Reporting\\CustomerMonthlyProjects\\CustomerMonthlyProjectsForm";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    let forms: [(&str, AddFields); 5] = [
        (PROJECT_DATE_RANGE_FORM, date_range),
        (PROJECT_DETAILS_FORM, details),
        (PROJECT_INACTIVE_FORM, inactive),
        (PROJECT_VIEW_FORM, overview),
        (CUSTOMER_PROJECTS_FORM, customer_projects),
    ];
    let forms = forms.map(|(class, add_fields)| -> FormTypeRef {
        Arc::new(ReportForm {
            context: Arc::clone(context),
            class,
            add_fields,
        })
    });
    forms.into()
}

/// `buildForm($builder, $options)`.
type AddFields =
    fn(&Arc<FormContext>, &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error>;

/// The form of a report.
struct ReportForm {
    context: Arc<FormContext>,
    class: &'static str,
    add_fields: AddFields,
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
        (self.add_fields)(&self.context, builder, options)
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

fn add_customer(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let options = php_array!["required" => false, "width" => false];
    builder.add("customer".into(), Some(CUSTOMER_TYPE), options)?;
    Ok(())
}

fn add_no_work(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let options = php_array!["required" => false, "label" => "includeNoWork"];
    builder.add("includeNoWork".into(), Some(checkbox_type::CLASS), options)?;
    Ok(())
}

/// The time zone of the user for a field with a date.
fn time_zones(options: &PhpArray) -> PhpArray {
    let zone = option(options, "timezone");
    php_array!["model_timezone" => zone.clone(), "view_timezone" => zone]
}

/// `ProjectDateRangeForm`.
fn date_range(
    _: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
) -> Result<(), Error> {
    add_customer(builder)?;
    let mut month = time_zones(options);
    month.insert("required", true.into());
    month.insert("label", false.into());
    builder.add("month".into(), Some(MONTH_PICKER_TYPE), month)?;
    add_no_work(builder)?;
    builder.add("view".into(), Some(hidden_type::CLASS), PhpArray::new())?;
    let budget = php_array![
        "placeholder" => Value::Null,
        "required" => false,
        "multiple" => false,
        "expanded" => true,
        "choices" => php_array![
            "all" => Value::Null,
            "includeNoBudget" => "none",
            "includeBudgetType_full" => "full",
            "includeBudgetType_month" => "month",
        ],
    ];
    builder.add("budgetType".into(), Some(choice_type::CLASS), budget)?;
    Ok(())
}

/// `ProjectDetailsForm`.
fn details(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    _: &PhpArray,
) -> Result<(), Error> {
    add_project(context, builder)
}

/// Adds the project of a report. A selected project can be hidden.
///
/// # Errors
///
/// The field cannot be added.
pub fn add_project(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
) -> Result<(), Error> {
    let options = php_array!["ignore_date" => true, "required" => false, "width" => false];
    let projects = |context: &Arc<FormContext>, selected: Vec<i64>| {
        query(context, move |context| {
            let manager = context.database.manager()?;
            choices::with_customers(choices::projects(
                manager,
                &context.viewer,
                &selected,
                &[],
                None,
                None,
            )?)
        })
    };
    let mut all = options.clone();
    all.insert("query_builder", projects(context, Vec::new()));
    builder.add("project".into(), Some(PROJECT_TYPE), all)?;
    let context = Arc::clone(context);
    let listener = form_event::listener(move |event| {
        let mut options = options.clone();
        let selected = submitted_ids(event.get_data(), "project");
        options.insert("query_builder", projects(&context, selected));
        event
            .get_form()
            .add("project".into(), Some(PROJECT_TYPE), &options)
    });
    builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)?;
    Ok(())
}

/// `ProjectInactiveForm`.
fn inactive(
    _: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
) -> Result<(), Error> {
    let mut date = time_zones(options);
    date.insert("label", "last_record_before".into());
    builder.add("lastChange".into(), Some(DATE_PICKER_TYPE), date)?;
    Ok(())
}

/// `ProjectViewForm`.
fn overview(
    _: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    _: &PhpArray,
) -> Result<(), Error> {
    add_customer(builder)?;
    let budget = php_array![
        "label" => false,
        "required" => false,
        "placeholder" => Value::Null,
        "expanded" => true,
        "choices" => php_array![
            "all" => Value::Null,
            "includeWithBudget" => true,
            "includeNoBudget" => false,
        ],
    ];
    builder.add("budgetType".into(), Some(choice_type::CLASS), budget)?;
    add_no_work(builder)
}

/// `CustomerMonthlyProjectsForm`.
fn customer_projects(
    _: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
) -> Result<(), Error> {
    add_customer(builder)?;
    let mut date = time_zones(options);
    date.insert("start_date", option(options, "start_date"));
    builder.add("date".into(), Some(MONTH_PICKER_TYPE), date)?;
    builder.add("sumType".into(), Some(REPORT_SUM_TYPE), PhpArray::new())?;
    Ok(())
}
