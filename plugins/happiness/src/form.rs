//! `Form/HappinessReportForm.php`: which records the report has.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::date_range::DATE_RANGE_TYPE;
use kimai_rs::form::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, option, query, set_defaults};
use kimai_rs::repository::choices::{self, ActivityScope};
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

/// `HappinessReportForm::class`.
pub(crate) const REPORT_FORM: &str = "KimaiPlugin\\HappinessBundle\\Form\\HappinessReportForm";

pub(crate) struct ReportForm(pub(crate) Arc<FormContext>);

/// The id of a text that is not a number: nothing has it.
const NOTHING: i64 = -1;

/// The ids that the user selected in a field.
fn selected(data: &PhpArray, name: &str) -> Vec<i64> {
    let id = |value: &Value| match to_int(value) {
        0 if value.is_truthy() && !is_numeric(&value.to_php_string().unwrap_or_default()) => {
            NOTHING
        }
        id => id,
    };
    let ids = match option(data, name) {
        Value::Array(ids) => ids.values().map(id).collect(),
        value => vec![id(&value)],
    };
    ids.into_iter().filter(|id| *id != 0).collect()
}

/// `addProjectField(…)`: the options of the field.
fn projects(context: &Arc<FormContext>, customers: Vec<i64>, selected: Vec<i64>) -> PhpArray {
    let projects = query(context, move |context| {
        let manager = context.database.manager()?;
        choices::projects(manager, &context.viewer, &selected, &customers, None, None)
    });
    php_array![
        "required" => false,
        "multiple" => true,
        "activity_enabled" => "projects[]",
        "activity_select" => "activities",
        "ignore_date" => true,
        "api_data" => php_array![
            "select" => "activities",
            "route" => "get_activities",
            "route_params" => php_array!["projects[]" => "%projects[]%", "visible" => 1],
            "empty_route_params" => php_array!["visible" => 1],
        ],
        "query_builder" => projects,
    ]
}

/// `addActivityField(…)`: the options of the field. Without a project, the
/// user can select the activities of all projects.
fn activities(context: &Arc<FormContext>, projects: Vec<i64>, selected: Vec<i64>) -> PhpArray {
    let activities = query(context, move |context| {
        if projects.is_empty() {
            let manager = context.database.manager()?;
            return choices::activities(manager, &context.viewer, &[], ActivityScope::All, None);
        }
        choices::activities_of(&context.database, &context.viewer, &selected, &projects)
    });
    php_array![
        "required" => false,
        "multiple" => true,
        "query_builder" => activities,
    ]
}

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        REPORT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let context = &self.0;
        let optional = php_array!["required" => false];
        builder.add("dateRange".into(), Some(DATE_RANGE_TYPE), optional)?;
        let customers = php_array![
            "required" => false,
            "multiple" => true,
            "project_enabled" => "customers[]",
            "project_select" => "projects",
            "ignore_date" => true,
        ];
        builder.add("customers".into(), Some(CUSTOMER_TYPE), customers)?;
        let first = projects(context, Vec::new(), Vec::new());
        builder.add("projects".into(), Some(PROJECT_TYPE), first)?;
        let first = activities(context, Vec::new(), Vec::new());
        builder.add("activities".into(), Some(ACTIVITY_TYPE), first)?;
        let users = php_array!["required" => false, "multiple" => true];
        builder.add("users".into(), Some(USER_TYPE), users)?;

        let context = Arc::clone(context);
        let listener = form_event::listener(move |event| {
            let Value::Array(data) = event.get_data() else {
                return Ok(());
            };
            let [of_customers, of_projects, of_activities] =
                ["customers", "projects", "activities"].map(|name| selected(data, name));
            let form = event.get_form();
            let options = projects(&context, of_customers, of_projects.clone());
            form.add("projects".into(), Some(PROJECT_TYPE), &options)?;
            let options = activities(&context, of_projects, of_activities);
            form.add("activities".into(), Some(ACTIVITY_TYPE), &options)
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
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
