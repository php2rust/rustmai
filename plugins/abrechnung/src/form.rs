//! `Form/AbrechnungToolbarForm.php`: the search form of the page.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::search::SEARCH_TERM_TYPE;
use kimai_rs::form::select::CUSTOMER_TYPE;
use kimai_rs::form::toolbar::timesheet::selected;
use kimai_rs::form::toolbar::{apply_base, base_data, set_toolbar_defaults, valid_values};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, option, query, text_option};
use kimai_rs::repository::choices;
use kimai_rs::repository::query::Order;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::filter::{Filter, ORDERS, Period, State};

/// `AbrechnungToolbarForm::class`.
pub(crate) const SEARCH_FORM: &str = "KimaiPlugin\\AbrechnungBundle\\Form\\AbrechnungToolbarForm";

pub(crate) struct SearchForm(pub(crate) Arc<FormContext>);

impl FormTypeInterface for SearchForm {
    fn class(&self) -> &'static str {
        SEARCH_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let customers = query(&self.0, |context| {
            choices::customers(context.database.manager()?, &context.viewer, &[], None)
        });
        let customers = php_array![
            "multiple" => true,
            "required" => false,
            "query_builder" => customers,
        ];
        let users = php_array!["label" => "user", "multiple" => true, "required" => false];
        let states = [State::Open, State::Billed, State::All].map(State::name);
        let states = states.map(|name| (format!("abrechnung.state_{name}"), Value::from(name)));
        let state = php_array![
            "label" => "abrechnung.state",
            "search" => false,
            "choices" => PhpArray::from_iter(states),
        ];
        let order = php_array![
            "asc" => Order::Ascending.keyword(),
            "desc" => Order::Descending.keyword(),
        ];
        let order = php_array!["label" => "order", "search" => false, "choices" => order];
        let columns = PhpArray::from_iter(ORDERS.map(|name| (name, Value::from(name))));
        let columns = php_array!["search" => false, "label" => "orderBy", "choices" => columns];
        for (name, class, options) in [
            ("searchTerm", SEARCH_TERM_TYPE, PhpArray::new()),
            ("customers", CUSTOMER_TYPE, customers),
            ("users", USER_TYPE, users),
            ("state", choice_type::CLASS, state),
            (
                "period",
                hidden_type::CLASS,
                php_array!["required" => false],
            ),
            ("page", hidden_type::CLASS, php_array!["empty_data" => 1]),
            ("order", choice_type::CLASS, order),
            ("orderBy", choice_type::CLASS, columns),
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

/// The data of the form for a new query.
pub(crate) fn data(filter: &Filter) -> Value {
    let mut data = base_data(&filter.base);
    data.insert("customers", PhpArray::new().into());
    data.insert("users", PhpArray::new().into());
    data.insert("state", filter.state.name().into());
    data.insert("period", Value::Null);
    StdClass::object(data)
}

/// The customers and the users of the search.
#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) customers: PhpArray,
    pub(crate) users: PhpArray,
}

/// Puts the submitted data in the query.
pub(crate) fn apply(form: &FormRef, filter: &mut Filter) -> Result<Selection, Error> {
    let values = valid_values(form)?;
    apply_base(&values, &mut filter.base);
    filter.state = State::of(&text_option(&values, "state"));
    filter.period = Period::parse(&text_option(&values, "period"));
    let entities = |name| -> Result<_, Error> {
        let entities = selected(&option(&values, name))?;
        let ids = entities.iter().map(kimai_rs::doctrine::entity::id);
        let ids = ids.collect::<Result<Vec<_>, _>>()?;
        let entities = entities.into_iter().map(Value::Object);
        Ok((ids, PhpArray::list(entities)))
    };
    let (customers, customer_list) = entities("customers")?;
    let (users, user_list) = entities("users")?;
    filter.customers = customers;
    filter.users = users;
    Ok(Selection {
        customers: customer_list,
        users: user_list,
    })
}
