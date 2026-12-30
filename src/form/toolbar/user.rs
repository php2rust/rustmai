//! `src/Form/Toolbar/UserToolbarForm.php`: the search form of the list with
//! the users.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{
    add_page_and_order, apply_base, base_data, is_valid, selected_ids, set_toolbar_defaults,
    text_option, valid_values,
};
use crate::form::FormContext;
use crate::form::entity::TEAM_TYPE;
use crate::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use crate::form::user::USER_ROLE_TYPE;
use crate::repository::query::{UserQuery, Visibility};
use crate::repository::team;

/// `UserToolbarForm::class`.
pub const USER_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\UserToolbarForm";

/// `UserQuery::USER_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 5] = [
    ("username", "username"),
    ("alias", "alias"),
    ("title", "title"),
    ("email", "email"),
    ("system_account", "systemAccount"),
];

/// `UserToolbarForm`.
pub struct UserToolbarForm(pub Arc<FormContext>);

impl FormTypeInterface for UserToolbarForm {
    fn class(&self) -> &'static str {
        USER_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        let role = php_array!["required" => false];
        builder.add("role".into(), Some(USER_ROLE_TYPE), role)?;
        // `ToolbarHelper::cleanupForm()`.
        if team::exist(self.0.database.manager()?)? {
            let teams = php_array!["label" => "team", "multiple" => true, "required" => false];
            builder.add("searchTeams".into(), Some(TEAM_TYPE), teams)?;
        }
        let visibility = php_array!["label" => "active"];
        builder.add("visibility".into(), Some(VISIBILITY_TYPE), visibility)?;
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
pub fn data(query: &UserQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("role", Value::Null);
    data.insert("searchTeams", PhpArray::new().into());
    data.insert("visibility", query.visibility.value().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut UserQuery) -> Result<(), Error> {
    let values = valid_values(form)?;
    apply_base(&values, &mut query.base);
    let role = text_option(&values, "role");
    query.role = (!role.is_empty()).then_some(role);
    if form.has("searchTeams") {
        let teams = form.get("searchTeams")?;
        if is_valid(&teams)? {
            query.teams = selected_ids(&teams)?;
        }
    }
    let visibility = values.get(&Key::from("visibility")).map(to_int);
    if let Some(visibility) = visibility.and_then(Visibility::from_value) {
        query.visibility = visibility;
    }
    Ok(())
}
