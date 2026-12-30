//! `src/Form/Toolbar/TeamToolbarForm.php`: the search form of the list with
//! the teams.

use std::any::Any;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{
    add_page_and_order, apply_base, base_data, selected_ids, set_toolbar_defaults, valid_values,
};
use crate::form::search::SEARCH_TERM_TYPE;
use crate::form::user::USER_TYPE;
use crate::repository::query::TeamQuery;

/// `TeamToolbarForm::class`.
pub const TEAM_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\TeamToolbarForm";

/// `TeamQuery::TEAM_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 1] = [("name", "name")];

/// `TeamToolbarForm`.
pub struct TeamToolbarForm;

impl FormTypeInterface for TeamToolbarForm {
    fn class(&self) -> &'static str {
        TEAM_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let users = php_array!["label" => "user", "multiple" => true, "required" => false];
        builder.add("users".into(), Some(USER_TYPE), users)?;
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
pub fn data(query: &TeamQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("users", PhpArray::new().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut TeamQuery) -> Result<(), Error> {
    apply_base(&valid_values(form)?, &mut query.base);
    let users = form.get("users")?;
    // A user that the list does not have is an error of the field, but the query
    // has no default value for the users, so it keeps the others.
    if users.is_synchronized() {
        query.users = selected_ids(&users)?;
    }
    Ok(())
}
