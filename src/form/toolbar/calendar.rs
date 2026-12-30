//! `src/Form/Toolbar/CalendarToolbarForm.php` and
//! `src/Form/Type/CalendarViewType.php`: the day, the period and the user of
//! the calendar.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::calendar;
use crate::doctrine::entity::text;
use crate::form::fields::DAY_PICKER_TYPE;
use crate::form::preferences::choices;
use crate::form::user::USER_TYPE;
use crate::form::{FormContext, is_on, set_defaults};

/// `CalendarToolbarForm::class`.
pub const CALENDAR_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\CalendarToolbarForm";
/// `CalendarViewType::class`.
pub const CALENDAR_VIEW_TYPE: &str = "App\\Form\\Type\\CalendarViewType";

/// `CalendarViewType::CHOICES`.
pub const CALENDAR_VIEWS: [(&str, &str); 3] = [
    ("month", "month"),
    ("agendaWeek", "week"),
    ("agendaDay", "day"),
];

/// `CalendarToolbarForm`.
pub struct CalendarToolbarForm(Arc<FormContext>);

impl CalendarToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for CalendarToolbarForm {
    fn class(&self) -> &'static str {
        CALENDAR_TOOLBAR_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let timezone = self.0.timezone.as_str();
        let day = php_array!["model_timezone" => timezone, "view_timezone" => timezone];
        builder.add("date".into(), Some(DAY_PICKER_TYPE), day)?;
        builder.add("view".into(), Some(CALENDAR_VIEW_TYPE), PhpArray::new())?;
        if is_on(options, "change_user") {
            let user = php_array![
                "required" => false,
                "attr" => php_array!["onchange" => "this.form.submit()"],
            ];
            builder.add("user".into(), Some(USER_TYPE), user)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
                ("change_user", true.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `CalendarViewType`.
pub struct CalendarViewType;

impl FormTypeInterface for CalendarViewType {
    fn class(&self) -> &'static str {
        CALENDAR_VIEW_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |value: &Value| Ok(calendar::view(&text(value).unwrap_or_default()).into()),
            |value: &Value| Ok(value.clone()),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("required", true.into()),
                ("choices", choices(&CALENDAR_VIEWS).into()),
                ("search", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
