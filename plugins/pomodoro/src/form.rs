//! `FocusController::timerForm()`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::fields::{DESCRIPTION_TYPE, META_FIELDS_TYPE};
use kimai_rs::form::select::TAGS_TYPE;
use kimai_rs::form::timesheet::add_new_work;
use kimai_rs::form::{FormContext, define, option};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::validator::ConstraintObject;

/// The two forms: one for work, one for a break.
pub(crate) struct Kind {
    pub(crate) name: &'static str,
    /// The name of the class for the form.
    pub(crate) class: &'static str,
    /// The name of the form, which the names of its fields have.
    pub(crate) form: &'static str,
    pub(crate) route: &'static str,
    /// The name of the setting of the user.
    pub(crate) preference: &'static str,
    label: &'static str,
    pub(crate) minutes: i64,
    has_work: bool,
}

impl Kind {
    /// The user selects the project and the activity.
    pub(crate) const fn has_work(&self) -> bool {
        self.has_work
    }
}

pub(crate) static FOCUS: Kind = Kind {
    name: "focus",
    class: "KimaiPlugin\\PomodoroBundle\\FocusForm",
    form: "form",
    route: "pomodoro_focus",
    preference: "pomodoro_focus_minutes",
    label: "Focus duration (minutes)",
    minutes: 25,
    has_work: true,
};
pub(crate) static BREAK: Kind = Kind {
    name: "break",
    class: "KimaiPlugin\\PomodoroBundle\\BreakForm",
    form: "break",
    route: "pomodoro_break",
    preference: "pomodoro_break_minutes",
    label: "Break duration (minutes)",
    minutes: 5,
    has_work: false,
};

/// The option with the first number of minutes.
pub(crate) const MINUTES: &str = "minutes";
/// The option with the address that stores another first number.
pub(crate) const DEFAULT_URL: &str = "default_url";

pub(crate) struct TimerForm {
    pub(crate) kind: &'static Kind,
    pub(crate) context: Arc<FormContext>,
}

impl FormTypeInterface for TimerForm {
    fn class(&self) -> &'static str {
        self.kind.class
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        if self.kind.has_work {
            let project = Timesheet::of(&option(options, "data"));
            let project = project.map_or(Ok(None), |record| record.project())?;
            let not_blank = NotBlank::new(NotBlankOptions::default());
            let not_blank = ConstraintObject::list(&[Arc::new(not_blank)]);
            let more = php_array!["constraints" => not_blank];
            add_new_work(&self.context, builder, project, &more)?;
            for (name, class) in [("description", DESCRIPTION_TYPE), ("tags", TAGS_TYPE)] {
                builder.add(name.into(), Some(class), php_array!["required" => false])?;
            }
        }
        builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
        let minutes = php_array![
            "mapped" => false,
            "data" => option(options, MINUTES),
            "label" => self.kind.label,
            "attr" => php_array![
                "inputmode" => "numeric",
                "pattern" => "[0-9]+",
                "data-default-url" => option(options, DEFAULT_URL),
            ],
        ];
        builder.add("minutes".into(), Some(text_type::CLASS), minutes)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, MINUTES, &["string"], "")?;
        define(resolver, DEFAULT_URL, &["string"], "")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
