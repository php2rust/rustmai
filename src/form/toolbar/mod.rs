//! `src/Form/Toolbar/ToolbarFormTrait.php`: what the search forms of all
//! lists have.
//!
//! The data of a search form is an object with the names of the fields. Each
//! form has a function `data` and a function `apply`, which exchange it with
//! the query of the list. It is not an array, because the validator checks
//! each entity in an array, and a search must also find an entity that
//! breaks a rule.

pub mod customer;
pub mod project;
pub mod timesheet;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_options_resolver::OptionsResolver;

use super::search::PAGE_SIZE_TYPE;
use super::{option, set_defaults, text_option};
use crate::repository::query::{BaseQuery, Order};
use crate::search_term::SearchTerm;

/// `addPageSizeChoice()`, `addHiddenPagination()`, `addOrder()` and
/// `addOrderBy()`: the last fields of a search form. A column has a label and
/// a name.
fn add_page_and_order(
    builder: &dyn FormBuilderInterface,
    columns: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> Result<(), Error> {
    let columns: PhpArray = columns
        .into_iter()
        .map(|(label, name)| (label, Value::from(name)))
        .collect();
    let order = php_array![
        "asc" => Order::Ascending.keyword(),
        "desc" => Order::Descending.keyword(),
    ];
    let fields = [
        ("size", PAGE_SIZE_TYPE, PhpArray::new()),
        ("page", hidden_type::CLASS, php_array!["empty_data" => 1]),
        (
            "order",
            choice_type::CLASS,
            php_array!["label" => "order", "search" => false, "choices" => order],
        ),
        (
            "orderBy",
            choice_type::CLASS,
            php_array!["search" => false, "label" => "orderBy", "choices" => columns],
        ),
    ];
    for (name, class, options) in fields {
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// `configureOptions()`: the options that each search form has.
fn set_toolbar_defaults(resolver: &OptionsResolver) -> Result<(), Error> {
    set_defaults(
        resolver,
        [
            ("data_class", StdClass::CLASS.into()),
            ("csrf_protection", Value::Bool(false).into()),
        ],
    )
}

/// The data of the fields that each search form has.
fn base_data(query: &BaseQuery) -> PhpArray {
    php_array![
        "searchTerm" => Value::Null,
        "size" => query.page_size,
        "page" => query.page,
        "order" => query.order.keyword(),
        "orderBy" => query.order_by.as_str(),
    ]
}

/// The ids that are selected in a field.
fn selected_ids(field: &FormRef) -> Result<Vec<i64>, Error> {
    Ok(match field.get_view_data()? {
        Value::Array(ids) => ids.values().map(to_int).collect(),
        _ => Vec::new(),
    })
}

/// The ids that a field of the submitted data has.
fn submitted_ids(data: &Value, name: &str) -> Vec<i64> {
    let Value::Array(data) = data else {
        return Vec::new();
    };
    match option(data, name) {
        Value::Null => Vec::new(),
        Value::Array(ids) => ids.values().map(to_int).collect(),
        Value::String(text) if text.is_empty() => Vec::new(),
        id => vec![to_int(&id)],
    }
}

/// A field with an error does not change the query (`resetByFormError()`).
fn is_valid(field: &FormRef) -> Result<bool, Error> {
    Ok(field.is_synchronized() && field.get_errors(true, true)?.count() == 0)
}

/// Puts the submitted data of the fields that each search form has in the
/// query.
fn apply_base(values: &PhpArray, query: &mut BaseQuery) {
    let search = text_option(values, "searchTerm");
    query.search_term = (!search.is_empty()).then(|| SearchTerm::new(&search));
    let number = |name: &str| to_int(&option(values, name));
    let (size, page) = (number("size"), number("page"));
    if size > 0 {
        query.page_size = size;
    }
    if page > 0 {
        query.page = page;
    }
    let column = text_option(values, "orderBy");
    if !column.is_empty() {
        query.order_by = column;
    }
    match text_option(values, "order").as_str() {
        "ASC" => query.order = Order::Ascending,
        "DESC" => query.order = Order::Descending,
        _ => {}
    }
}
