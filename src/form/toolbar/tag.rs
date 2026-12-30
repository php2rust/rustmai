//! `src/Form/Toolbar/TagToolbarForm.php`: the search form of the list with
//! the tags.

use std::any::Any;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{add_page_and_order, apply_base, base_data, set_toolbar_defaults, valid_values};
use crate::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use crate::repository::query::{TagQuery, Visibility};

/// `TagToolbarForm::class`.
pub const TAG_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\TagToolbarForm";

/// `TagQuery::TAG_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 2] = [("name", "name"), ("amount", "amount")];

/// `TagToolbarForm`.
pub struct TagToolbarForm;

impl FormTypeInterface for TagToolbarForm {
    fn class(&self) -> &'static str {
        TAG_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let options = php_array!["label" => "visible"];
        builder.add("visibility".into(), Some(VISIBILITY_TYPE), options)?;
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        add_page_and_order(builder, ORDER_COLUMNS)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &TagQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("visibility", query.visibility.value().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut TagQuery) -> Result<(), Error> {
    let values = valid_values(form)?;
    apply_base(&values, &mut query.base);
    let visibility = values.get(&Key::from("visibility")).map(to_int);
    if let Some(visibility) = visibility.and_then(Visibility::from_value) {
        query.visibility = visibility;
    }
    Ok(())
}
