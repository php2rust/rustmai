//! `Form/SharedProjectFormType.php` and `Form/SharedCustomerFormType.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use kimai_rs::form::set_defaults;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, form_type, password_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;

use crate::entity::PORTAL;
use crate::time_record::MergeMode;

pub(crate) const PASSWORD: &str = "password";
/// The value of the field for a portal that has a password.
pub(crate) const KEEP_PASSWORD: &str = "__DO_NOT_CHANGE__";

/// The name of a field and the end of the key of its label.
type Switch = (&'static str, &'static str);

/// The groups with their switches.
const GROUPS: [(&str, &str, [Switch; 2]); 3] = [
    (
        "tableOptions",
        "table_options",
        [
            ("entryUserVisible", "entry_user_visible"),
            ("entryRateVisible", "entry_rate_visible"),
        ],
    ),
    (
        "chartOptions",
        "chart_options",
        [
            ("annualChartVisible", "annual_chart_visible"),
            ("monthlyChartVisible", "monthly_chart_visible"),
        ],
    ),
    (
        "statisticsOptions",
        "statistics_options",
        [
            ("budgetStatsVisible", "budget_stats_visible"),
            ("timeBudgetStatsVisible", "time_budget_stats_visible"),
        ],
    ),
];

/// What a portal shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortalForm {
    Customer,
    Project,
}

impl PortalForm {
    pub(crate) const fn class_name(self) -> &'static str {
        match self {
            Self::Customer => "KimaiPlugin\\CustomerPortalBundle\\Form\\SharedCustomerFormType",
            Self::Project => "KimaiPlugin\\CustomerPortalBundle\\Form\\SharedProjectFormType",
        }
    }

    /// The form for the type in the address.
    pub(crate) fn from_type(name: &str) -> Option<Self> {
        match name {
            "customer" => Some(Self::Customer),
            "project" => Some(Self::Project),
            _ => None,
        }
    }
}

/// The form types of the plugin.
pub(crate) fn all() -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(PortalForm::Customer),
        Arc::new(PortalForm::Project),
    ]
}

fn label(name: &str) -> String {
    format!("shared_project_timesheets.manage.form.{name}")
}

impl FormTypeInterface for PortalForm {
    fn class(&self) -> &'static str {
        self.class_name()
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let (owner, class) = match self {
            Self::Customer => ("customer", CUSTOMER_TYPE),
            Self::Project => ("project", PROJECT_TYPE),
        };
        builder.add(owner.into(), Some(class), php_array!["required" => true])?;
        let modes = php_array![
            "label" => label("record_merge_mode"),
            "required" => true,
            "choices" => MergeMode::choices(),
        ];
        builder.add("recordMergeMode".into(), Some(choice_type::CLASS), modes)?;
        let password = php_array![
            "label" => "password",
            "required" => false,
            "always_empty" => false,
            "mapped" => false,
            "help" => label("password_hint"),
        ];
        builder.add(PASSWORD.into(), Some(password_type::CLASS), password)?;
        for (name, group_label, switches) in GROUPS {
            let options = php_array![
                "label" => label(group_label),
                "inherit_data" => true,
                "required" => false,
            ];
            let group = builder.create(name, Some(form_type::CLASS), options)?;
            for (name, switch_label) in switches {
                let options = php_array!["label" => label(switch_label), "required" => false];
                group.add(name.into(), Some(YES_NO_TYPE), options)?;
            }
            builder.add(group.into(), None, PhpArray::new())?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.sharedProject"];
        set_defaults(
            resolver,
            [("data_class", PORTAL.into()), ("attr", attributes.into())],
        )
    }

    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let password = form.get(PASSWORD)?.get_data()?;
        let password = password.to_php_string();
        // The page never has the password.
        if password.is_some_and(|password| !password.to_string_lossy().trim().is_empty()) {
            for (name, field) in view.children() {
                if name == PASSWORD {
                    field.set_var("value", Value::from(KEEP_PASSWORD));
                }
            }
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
