//! `Form/McpAuditToolbarForm.php`: the search form of the log.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, text};
use kimai_rs::form::date_range::{DATE_RANGE_TYPE, DateRange};
use kimai_rs::form::search::{PAGE_SIZE_TYPE, SEARCH_TERM_TYPE};
use kimai_rs::form::toolbar::timesheet::selected;
use kimai_rs::form::toolbar::{apply_base, set_toolbar_defaults, valid_values};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, option};
use kimai_rs::repository::query::{BaseQuery, Order};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::audit::{Filter, tool_names};
use crate::entity::CLIENT;
use crate::store;

pub(crate) const FORM: &str = "KimaiPlugin\\McpBundle\\Form\\McpAuditToolbarForm";

const STATUSES: [&str; 3] = ["success", "error", "unauthorized"];
/// The columns that can sort the log.
const COLUMNS: [&str; 4] = ["createdAt", "toolName", "status", "durationMs"];
const DEFAULT_COLUMN: &str = "createdAt";

/// The form type with the services for its choices.
pub(crate) struct SearchForm(pub Arc<FormContext>);

/// A field in which the user can select more than one value.
fn many(label: &str) -> PhpArray {
    php_array![
        "label" => label,
        "multiple" => true,
        "required" => false,
        "placeholder" => "all",
    ]
}

/// The same with fixed texts.
fn texts<'a>(label: &str, texts: impl IntoIterator<Item = &'a str>) -> PhpArray {
    let choices = texts.into_iter().map(|text| (text, Value::from(text)));
    let mut options = many(label);
    options.insert("choices", choices.collect::<PhpArray>().into());
    options.insert("attr", php_array!["data-renderer" => "default"].into());
    options
}

impl FormTypeInterface for SearchForm {
    fn class(&self) -> &'static str {
        FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let database = &self.0.database;
        let range = php_array!["required" => false, "allow_empty" => true];
        let choices = store::clients(database)?.into_iter().map(Value::Object);
        let mut clients = many("OAuth client");
        clients.insert("class", CLIENT.into());
        clients.insert("choice_label", "name".into());
        clients.insert("choices", PhpArray::list(choices).into());
        let mut users = many("user");
        users.insert("include_disabled", true.into());
        let tools = tool_names(database)?;
        let optional = || php_array!["required" => false];
        for (name, class, options) in [
            ("searchTerm", SEARCH_TERM_TYPE, PhpArray::new()),
            ("daterange", DATE_RANGE_TYPE, range),
            ("clients", entity_type::CLASS, clients),
            ("users", USER_TYPE, users),
            (
                "tools",
                choice_type::CLASS,
                texts("Tool", tools.iter().map(String::as_str)),
            ),
            ("statuses", choice_type::CLASS, texts("Status", STATUSES)),
            ("size", PAGE_SIZE_TYPE, optional()),
            ("page", hidden_type::CLASS, optional()),
            ("orderBy", hidden_type::CLASS, optional()),
            ("order", hidden_type::CLASS, optional()),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form before the user searches.
pub(crate) fn data() -> Value {
    let none = PhpArray::new;
    StdClass::object(php_array![
        "searchTerm" => Value::Null,
        "daterange" => Value::Null,
        "clients" => none(),
        "users" => none(),
        "tools" => none(),
        "statuses" => none(),
        "size" => 50,
        "page" => 1,
        "orderBy" => DEFAULT_COLUMN,
        "order" => Order::Descending.keyword(),
    ])
}

/// The submitted filter. A link that has not all fields of the form keeps
/// the first values of the others, for which the original shows an error.
pub(crate) fn read(form: &FormRef) -> Result<Filter, Error> {
    let mut base = BaseQuery::new(DEFAULT_COLUMN, Order::Descending);
    let mut values = PhpArray::new();
    if form.is_submitted() {
        values = valid_values(form)?;
        // The original also uses a text that is too short.
        values.insert("searchTerm", form.get("searchTerm")?.get_data()?);
        let order = option(&values, "order").to_php_string().unwrap_or_default();
        values.insert("order", Value::from(order.to_string_lossy().to_uppercase()));
    }
    apply_base(&values, &mut base);
    if !COLUMNS.contains(&base.order_by.as_str()) {
        DEFAULT_COLUMN.clone_into(&mut base.order_by);
    }
    let ids = |name: &str| -> Result<Vec<i64>, Error> {
        let entities = selected(&option(&values, name))?;
        let ids: Result<_, Thrown> = entities.iter().map(id).collect();
        Ok(ids?)
    };
    let texts = |name: &str| match option(&values, name) {
        Value::Array(texts) => texts.values().filter_map(text).collect(),
        _ => Vec::new(),
    };
    let range = DateRange::of(&option(&values, "daterange")).unwrap_or_default();
    Ok(Filter {
        begin: range.begin,
        end: range.end,
        clients: ids("clients")?,
        users: ids("users")?,
        tools: texts("tools"),
        statuses: texts("statuses"),
        base,
    })
}
