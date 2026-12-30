//! `src/Form/Toolbar/ProjectToolbarForm.php`: the search form of the list
//! with the projects.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::{
    CustomerChoice, ProjectDates, add_customers, add_page_and_order, apply_base, base_data,
    is_valid, selected_ids, set_toolbar_defaults,
};
use crate::form::FormContext;
use crate::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use crate::form::select::CUSTOMER_TYPE;
use crate::repository::query::{ProjectQuery, Visibility};

/// `ProjectToolbarForm::class`.
pub const PROJECT_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\ProjectToolbarForm";

/// `ProjectQuery::PROJECT_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 12] = [
    ("name", "name"),
    ("description", "comment"),
    ("project_number", "number"),
    ("customer", "customer"),
    ("orderNumber", "orderNumber"),
    ("orderDate", "orderDate"),
    ("project_start", "project_start"),
    ("project_end", "project_end"),
    ("project_locked_until", "lockedUntil"),
    ("budget", "budget"),
    ("timeBudget", "timeBudget"),
    ("visible", "visible"),
];

/// `ProjectToolbarForm`.
pub struct ProjectToolbarForm(Arc<FormContext>);

impl ProjectToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for ProjectToolbarForm {
    fn class(&self) -> &'static str {
        PROJECT_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        // This one only keeps the position in the form.
        let empty = php_array!["choices" => PhpArray::new(), "multiple" => true];
        builder.add("customers".into(), Some(CUSTOMER_TYPE), empty)?;
        let options = php_array!["label" => "visible"];
        builder.add("visibility".into(), Some(VISIBILITY_TYPE), options)?;
        add_page_and_order(builder, ORDER_COLUMNS)?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            add_customers(
                &context,
                event,
                CustomerChoice {
                    projects: "project",
                    dates: ProjectDates::Searched,
                    keeps_selected: false,
                },
            )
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
pub fn data(query: &ProjectQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("customers", PhpArray::new().into());
    data.insert("visibility", query.visibility.value().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut ProjectQuery) -> Result<(), Error> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        if !is_valid(&field)? {
            continue;
        }
        if name == "customers" {
            query.customers = selected_ids(&field)?;
        } else {
            values.insert(name.as_str(), field.get_data()?);
        }
    }
    apply_base(&values, &mut query.base);
    let visibility = values.get(&Key::from("visibility")).map(to_int);
    if let Some(visibility) = visibility.and_then(Visibility::from_value) {
        query.visibility = visibility;
    }
    Ok(())
}
