//! `Form/GoogleCalendarSettingsForm.php`.

use std::any::Any;

use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::{define, option, set_defaults};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, integer_type, textarea_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::account::{ACCOUNT, PRIMARY};

/// `GoogleCalendarSettingsForm::class`.
pub(crate) const SETTINGS_FORM: &str =
    "KimaiPlugin\\GoogleCalendarBundle\\Form\\GoogleCalendarSettingsForm";
/// The option with the calendars.
pub(crate) const CALENDARS: &str = "calendars";
const EXAMPLE: &str =
    "Daily => Internal / Meeting\nACME => ACME Website\nCode review => / Development";

pub(crate) struct SettingsForm;

impl FormTypeInterface for SettingsForm {
    fn class(&self) -> &'static str {
        SETTINGS_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let calendar = php_array![
            "label" => "gcal.calendar",
            "choices" => option(options, CALENDARS),
            "required" => true,
        ];
        let rules = php_array![
            "label" => "gcal.mapping_rules",
            "help" => "gcal.mapping_rules_help",
            "required" => false,
            "attr" => php_array!["rows" => 5, "placeholder" => EXAMPLE],
        ];
        let free = php_array!["label" => "gcal.skip_free", "help" => "gcal.skip_free_help"];
        let tasks = php_array!["label" => "gcal.sync_tasks", "help" => "gcal.sync_tasks_help"];
        let duration = php_array![
            "label" => "gcal.task_duration",
            "attr" => php_array!["min" => 1, "max" => 1440],
        ];
        for (name, class, options) in [
            ("calendarId", choice_type::CLASS, calendar),
            ("mappingRules", textarea_type::CLASS, rules),
            (
                "syncEvents",
                YES_NO_TYPE,
                php_array!["label" => "gcal.sync_events"],
            ),
            (
                "skipDeclined",
                YES_NO_TYPE,
                php_array!["label" => "gcal.skip_declined"],
            ),
            ("skipFree", YES_NO_TYPE, free),
            ("syncTasks", YES_NO_TYPE, tasks),
            ("taskDuration", integer_type::CLASS, duration),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", ACCOUNT.into()),
                ("translation_domain", "messages".into()),
            ],
        )?;
        let primary = php_array![PRIMARY => PRIMARY];
        define(resolver, CALENDARS, &["array"], Value::Array(primary))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
