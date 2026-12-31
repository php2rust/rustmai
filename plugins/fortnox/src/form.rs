//! `Form/TimeReportType.php` and `Form/Model/TimeReportFilter.php`: the
//! project and the days of a report.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::form::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use kimai_rs::form::timesheet::current_projects;
use kimai_rs::form::{FormContext, option};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, date_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::listener;
use symfony_form::form_events;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

/// `TimeReportType::class`.
pub(crate) const REPORT_FORM: &str = "KimaiPlugin\\FortnoxBundle\\Form\\TimeReportType";

/// `TimeReportFilter`: the values of the form.
pub(crate) struct Filter(pub(crate) Value);

impl Filter {
    pub(crate) fn new(begin: Value, end: Value) -> Self {
        Self(StdClass::object(php_array![
            "customer" => Value::Null,
            "project" => Value::Null,
            "begin" => begin,
            "end" => end,
            "billableOnly" => true,
            "notExportedOnly" => true,
        ]))
    }

    /// The filter with other values.
    pub(crate) fn with(&self, values: PhpArray) -> Self {
        let mut all = self.values();
        for (name, value) in &values {
            all.insert(name.clone(), value.clone());
        }
        Self(StdClass::object(all))
    }

    fn values(&self) -> PhpArray {
        let filter = self.0.as_object();
        filter.map(|filter| filter.properties()).unwrap_or_default()
    }

    pub(crate) fn get(&self, name: &str) -> Value {
        option(&self.values(), name)
    }
}

/// `#[Assert\NotNull]`.
fn not_null() -> Value {
    ConstraintObject::list(&[Arc::new(NotNull::default_constraint()) as Arc<dyn Constraint>])
}

/// The number of an entity, or the one that the user sent.
fn number(value: &Value) -> Result<Vec<i64>, Error> {
    let id = match value {
        Value::Object(entity) => id_of(entity)?,
        Value::Null => None,
        value if value.to_php_string().is_some_and(|text| text.is_empty()) => None,
        value => Some(to_int(value)),
    };
    Ok(id.into_iter().collect())
}

pub(crate) struct ReportForm(pub(crate) Arc<FormContext>);

impl ReportForm {
    /// The options of the project: those of the customer, and the selected
    /// one.
    fn project(context: &Arc<FormContext>, project: Vec<i64>, customer: Vec<i64>) -> PhpArray {
        php_array![
            "placeholder" => "fortnox.form.choose_project",
            "label" => "fortnox.form.project",
            "activity_enabled" => false,
            "query_builder" => current_projects(context, project, customer),
            "constraints" => not_null(),
        ]
    }
}

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        REPORT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let customer = php_array![
            "placeholder" => "fortnox.form.choose_customer",
            "label" => "fortnox.form.customer",
            "project_enabled" => true,
            "project_select" => "project",
            "start_date_param" => "%begin%",
            "end_date_param" => "%end%",
            "constraints" => not_null(),
        ];
        builder.add("customer".into(), Some(CUSTOMER_TYPE), customer)?;
        let project = Self::project(&self.0, Vec::new(), Vec::new());
        builder.add("project".into(), Some(PROJECT_TYPE), project)?;
        for (name, label) in [("begin", "fortnox.form.begin"), ("end", "fortnox.form.end")] {
            let day = php_array![
                "widget" => "single_text",
                "label" => label,
                "model_timezone" => self.0.timezone.as_str(),
                "view_timezone" => self.0.timezone.as_str(),
                "constraints" => not_null(),
            ];
            builder.add(name.into(), Some(date_type::CLASS), day)?;
        }
        for (name, label) in [
            ("billableOnly", "fortnox.form.billable_only"),
            ("notExportedOnly", "fortnox.form.not_exported_only"),
        ] {
            let choice = php_array!["required" => false, "label" => label];
            builder.add(name.into(), Some(checkbox_type::CLASS), choice)?;
        }
        for event in [form_events::PRE_SET_DATA, form_events::PRE_SUBMIT] {
            let context = Arc::clone(&self.0);
            let change = listener(move |event| {
                let data = event.get_data();
                let values = match data {
                    Value::Object(filter) => filter.properties(),
                    Value::Array(values) => values.clone(),
                    _ => PhpArray::new(),
                };
                let selected = |name: &str| {
                    let value = values.get(&Key::from(name));
                    value.map_or(Ok(Vec::new()), number)
                };
                let options = Self::project(&context, selected("project")?, selected("customer")?);
                let form = event.get_form();
                form.add("project".into(), Some(PROJECT_TYPE), &options)
            });
            builder.add_event_listener(event, change, 0)?;
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
