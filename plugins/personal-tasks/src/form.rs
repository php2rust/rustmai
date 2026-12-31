//! `Form/PersonalTaskType.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT};
use kimai_rs::form::{FormContext, query, set_defaults};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    choice_type, date_type, integer_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::task::{Choices, PRIORITIES, STATUSES, TASK};

/// `PersonalTaskType::class`.
pub(crate) const TASK_FORM: &str = "KimaiPlugin\\PersonalTasksBundle\\Form\\PersonalTaskType";

pub(crate) struct TaskForm(pub(crate) Arc<FormContext>);

/// `array_flip($choices)`.
fn flip(choices: Choices) -> PhpArray {
    let choices = choices.iter();
    let choices = choices.map(|(key, name)| (Key::from(*name), Value::from(*key)));
    choices.collect()
}

impl TaskForm {
    /// A field with the visible entities of a class.
    fn entities(&self, class: &'static str, label: &str, placeholder: &str) -> PhpArray {
        let entities = query(&self.0, move |context| {
            let mut builder = context.database.manager()?.create_query_builder();
            builder
                .select(vec!["e".into()])?
                .from(class, "e", None)?
                .and_where(vec!["e.visible = true".into()])?
                .order_by("e.name", Some("ASC".into()))?;
            Ok(builder)
        });
        php_array![
            "label" => label,
            "class" => class,
            "choice_label" => "name",
            "required" => false,
            "placeholder" => placeholder,
            "query_builder" => entities,
        ]
    }
}

impl FormTypeInterface for TaskForm {
    fn class(&self) -> &'static str {
        TASK_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let title = php_array![
            "label" => "Título",
            "attr" => php_array![
                "placeholder" => "Ej: Calibrar sensor de ruido escuela...",
                "maxlength" => 180,
            ],
        ];
        let description = php_array![
            "label" => "Descripción / Notas",
            "required" => false,
            "attr" => php_array![
                "rows" => 3,
                "placeholder" => "Detalles, materiales necesarios o criterio de cierre...",
            ],
        ];
        let status = php_array!["label" => "Estado", "choices" => flip(STATUSES)];
        let priority = php_array!["label" => "Prioridad", "choices" => flip(PRIORITIES)];
        let project = self.entities(PROJECT, "Proyecto (opcional)", "— Sin proyecto —");
        let activity = self.entities(ACTIVITY, "Actividad (opcional)", "— Sin actividad —");
        let due = php_array![
            "label" => "Fecha límite",
            "required" => false,
            "widget" => "single_text",
            "input" => "datetime_immutable",
        ];
        let minutes = php_array![
            "label" => "Estimación (minutos)",
            "required" => false,
            "attr" => php_array!["min" => 0, "step" => 15, "placeholder" => "Ej: 60"],
        ];
        for (name, class, options) in [
            ("title", text_type::CLASS, title),
            ("description", textarea_type::CLASS, description),
            ("status", choice_type::CLASS, status),
            ("priority", choice_type::CLASS, priority),
            ("project", entity_type::CLASS, project),
            ("activity", entity_type::CLASS, activity),
            ("dueDate", date_type::CLASS, due),
            ("estimatedMinutes", integer_type::CLASS, minutes),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", TASK.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
