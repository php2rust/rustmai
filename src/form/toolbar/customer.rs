//! `src/Form/Toolbar/CustomerToolbarForm.php`: the search form of the list
//! with the customers.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_intl::Countries;
use symfony_options_resolver::OptionsResolver;

use super::{add_page_and_order, apply_base, base_data, is_valid, set_toolbar_defaults};
use crate::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use crate::form::{FormContext, define, text_option};
use crate::repository::customer;
use crate::repository::query::{CustomerQuery, Visibility};

/// `CustomerToolbarForm::class`.
pub const CUSTOMER_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\CustomerToolbarForm";

/// What `Countries::getName()` throws for a code that is not known.
const MISSING: &str = "Symfony\\Component\\Intl\\Exception\\MissingResourceException";

/// `CustomerQuery::CUSTOMER_ORDER_ALLOWED`: the labels and the columns.
const ORDER_COLUMNS: [(&str, &str); 17] = [
    ("name", "name"),
    ("description", "comment"),
    ("country", "country"),
    ("number", "number"),
    ("homepage", "homepage"),
    ("email", "email"),
    ("mobile", "mobile"),
    ("fax", "fax"),
    ("phone", "phone"),
    ("currency", "currency"),
    ("contact", "contact"),
    ("company", "company"),
    ("vat_id", "vat_id"),
    ("budget", "budget"),
    ("timeBudget", "timeBudget"),
    ("visible", "visible"),
    ("invoice_email", "invoice_email"),
];

/// `CustomerToolbarForm`.
pub struct CustomerToolbarForm(Arc<FormContext>);

impl CustomerToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }

    /// The countries of the customers: their codes by their names.
    fn countries(&self, locale: &str) -> Result<PhpArray, Error> {
        let mut choices = PhpArray::new();
        for code in customer::countries(self.0.database.manager()?)? {
            let name = Countries::get_name(&code, Some(locale));
            let name =
                name.map_err(|error| Error::php(Thrown::new(MISSING, error.message(), 0)))?;
            choices.insert(Key::from_bytes(name.as_bytes()), code.into());
        }
        choices.ksort();
        Ok(choices)
    }
}

impl FormTypeInterface for CustomerToolbarForm {
    fn class(&self) -> &'static str {
        CUSTOMER_TOOLBAR_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        let countries = self.countries(&text_option(options, "locale"))?;
        if !countries.is_empty() {
            let options = php_array![
                "label" => "country",
                "choices" => countries,
                "required" => false,
            ];
            builder.add("country".into(), Some(choice_type::CLASS), options)?;
        }
        let options = php_array!["label" => "visible"];
        builder.add("visibility".into(), Some(VISIBILITY_TYPE), options)?;
        add_page_and_order(builder, ORDER_COLUMNS)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)?;
        define(
            resolver,
            "locale",
            &["string"],
            Value::from(self.0.locale.as_str()),
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &CustomerQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("country", Value::Null);
    data.insert("visibility", query.visibility.value().into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut CustomerQuery) -> Result<(), Error> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        if is_valid(&field)? {
            values.insert(name.as_str(), field.get_data()?);
        }
    }
    apply_base(&values, &mut query.base);
    let country = text_option(&values, "country");
    query.country = (!country.is_empty()).then_some(country);
    let visibility = values.get(&Key::from("visibility")).map(to_int);
    if let Some(visibility) = visibility.and_then(Visibility::from_value) {
        query.visibility = visibility;
    }
    Ok(())
}
