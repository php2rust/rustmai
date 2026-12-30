//! `src/Form/Toolbar/ActivityToolbarForm.php`: the search form of the list
//! with the activities.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::{
    CustomerChoice, ProjectDates, add_customers, add_page_and_order, add_projects, apply_base,
    base_data, is_valid, selected_ids, set_toolbar_defaults,
};
use crate::form::FormContext;
use crate::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use crate::form::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use crate::repository::query::{ActivityQuery, Visibility};

/// `ActivityToolbarForm::class`.
pub const ACTIVITY_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\ActivityToolbarForm";

/// `ActivityQuery::ACTIVITY_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 8] = [
    ("name", "name"),
    ("description", "comment"),
    ("activity_number", "number"),
    ("customer", "customer"),
    ("project", "project"),
    ("budget", "budget"),
    ("timeBudget", "timeBudget"),
    ("visible", "visible"),
];

/// `ActivityToolbarForm`.
pub struct ActivityToolbarForm(Arc<FormContext>);

impl ActivityToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for ActivityToolbarForm {
    fn class(&self) -> &'static str {
        ACTIVITY_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        // These two only keep the position in the form.
        for (name, class) in [("customers", CUSTOMER_TYPE), ("projects", PROJECT_TYPE)] {
            let empty = php_array!["choices" => PhpArray::new(), "multiple" => true];
            builder.add(name.into(), Some(class), empty)?;
        }
        let globals_only = php_array![
            "choices" => php_array!["yes" => 1, "no" => 0],
            "search" => false,
            "placeholder" => Value::Null,
            "required" => false,
            "label" => "globalsOnly",
        ];
        builder.add("globalsOnly".into(), Some(choice_type::CLASS), globals_only)?;
        let options = php_array!["label" => "visible"];
        builder.add("visibility".into(), Some(VISIBILITY_TYPE), options)?;
        add_page_and_order(builder, ORDER_COLUMNS)?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            add_customers(
                &context,
                event,
                CustomerChoice {
                    projects: "projects",
                    dates: ProjectDates::Any,
                    keeps_selected: false,
                },
            )?;
            add_projects(&context, event, "activity")
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &ActivityQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("customers", PhpArray::new().into());
    data.insert("projects", PhpArray::new().into());
    data.insert("globalsOnly", query.globals_only.into());
    data.insert("visibility", query.visibility.value().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut ActivityQuery) -> Result<(), Error> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        if !is_valid(&field)? {
            continue;
        }
        match name.as_str() {
            "customers" => query.customers = selected_ids(&field)?,
            "projects" => query.projects = selected_ids(&field)?,
            _ => values.insert(name.as_str(), field.get_data()?),
        }
    }
    apply_base(&values, &mut query.base);
    let value = |name: &str| values.get(&Key::from(name));
    query.globals_only = value("globalsOnly").is_some_and(Value::is_truthy);
    let visibility = value("visibility").map(to_int);
    if let Some(visibility) = visibility.and_then(Visibility::from_value) {
        query.visibility = visibility;
    }
    Ok(())
}
