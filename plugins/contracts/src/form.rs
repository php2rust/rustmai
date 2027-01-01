//! `Form/`: the forms for a contract and a licence, those of the API and the
//! search forms.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::id;
use kimai_rs::form::fields::{DATE_PICKER_TYPE, YES_NO_TYPE};
use kimai_rs::form::search::{SEARCH_TERM_TYPE, VISIBILITY_TYPE};
use kimai_rs::form::select::CUSTOMER_TYPE;
use kimai_rs::form::toolbar::{
    add_page_and_order, apply_base, base_data, set_toolbar_defaults, valid_values,
};
use kimai_rs::form::{FormContext, define, is_on, option, query, set_defaults, text_option};
use kimai_rs::repository::choices;
use kimai_rs::repository::query::{BaseQuery, Visibility};
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, currency_type, date_time_type, integer_type, money_type,
    number_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

use crate::entity::{CONTRACT, LICENSE};
use crate::query::{ContractQuery, Due};

pub(crate) const CONTRACT_FORM: &str = "KimaiPlugin\\ContractsBundle\\Form\\ContractEditForm";
pub(crate) const LICENSE_FORM: &str = "KimaiPlugin\\ContractsBundle\\Form\\LicenseEditForm";
pub(crate) const CONTRACT_API_FORM: &str =
    "KimaiPlugin\\ContractsBundle\\Form\\API\\ContractApiEditForm";
pub(crate) const LICENSE_API_FORM: &str =
    "KimaiPlugin\\ContractsBundle\\Form\\API\\LicenseApiEditForm";
pub(crate) const CONTRACT_SEARCH_FORM: &str =
    "KimaiPlugin\\ContractsBundle\\Form\\Toolbar\\ContractToolbarForm";
pub(crate) const LICENSE_SEARCH_FORM: &str =
    "KimaiPlugin\\ContractsBundle\\Form\\Toolbar\\LicenseToolbarForm";

/// The user can see the licences.
pub(crate) const INCLUDE_LICENSE: &str = "include_license";
/// A contract needs a begin, a price and a term.
const REQUIRE_DETAILS: &str = "require_details";
const DATE_FORMAT: &str = "date_format";
const DATE_TIME_FORMAT: &str = "datetime_format";

/// The form types of the plugin.
pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(ContractForm(Arc::clone(context))),
        Arc::new(LicenseForm),
        Arc::new(ContractApiForm),
        Arc::new(LicenseApiForm),
        Arc::new(ContractSearchForm),
        Arc::new(LicenseSearchForm),
    ]
}

/// A field with a name, a class and options.
type Field = (&'static str, &'static str, PhpArray);

fn add_all(
    builder: &dyn FormBuilderInterface,
    fields: impl IntoIterator<Item = Field>,
) -> Result<(), Error> {
    for (name, class, options) in fields {
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// The options of a field that can be empty.
fn optional(label: &str) -> PhpArray {
    php_array!["required" => false, "label" => label]
}

/// The options of a day that can be empty.
fn optional_day(options: &PhpArray, label: &str) -> PhpArray {
    let mut day = optional(label);
    let format = option(options, DATE_FORMAT);
    if !format.is_null() {
        day.insert("format", format);
    }
    day
}

/// The licences of a select box.
fn license_choice() -> Field {
    let mut options = optional("contracts.license");
    options.insert("class", LICENSE.into());
    options.insert("choice_label", "name".into());
    ("license", entity_type::CLASS, options)
}

/// `ContractEditForm`.
struct ContractForm(Arc<FormContext>);

impl ContractForm {
    /// The customers, with that of the contract.
    fn customer(&self, contract: &Value) -> Result<Field, Error> {
        let selected = match contract {
            Value::Object(contract) => kimai_rs::doctrine::entity::related(contract, "customer")?,
            _ => None,
        };
        let selected: Vec<i64> = selected.as_ref().map(id).transpose()?.into_iter().collect();
        let customers = query(&self.0, move |context| {
            let manager = context.database.manager()?;
            choices::customers(manager, &context.viewer, &selected, None)
        });
        let options = php_array![
            "required" => false,
            "query_builder" => customers,
            "help" => "contracts.customer.help",
        ];
        Ok(("customer", CUSTOMER_TYPE, options))
    }
}

impl FormTypeInterface for ContractForm {
    fn class(&self) -> &'static str {
        CONTRACT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let is_required = is_on(options, REQUIRE_DETAILS);
        let detail = |mut detail: PhpArray| {
            detail.insert("required", is_required.into());
            if is_required {
                let rules = ConstraintObject::list(&[Arc::new(NotNull::default_constraint())]);
                detail.insert("constraints", rules);
            }
            detail
        };
        let name = php_array![
            "label" => "contracts.contract",
            "attr" => php_array!["autofocus" => "autofocus"],
        ];
        let price = php_array!["label" => "contracts.price", "currency" => "EUR"];
        let term = php_array![
            "label" => "contracts.term_months",
            "help" => "contracts.term_months.help",
        ];
        let day = |label: &str| optional_day(options, label);
        let label = |label: &str| php_array!["label" => label];
        add_all(
            builder,
            [
                self.customer(&option(options, "data"))?,
                (
                    "customerName",
                    text_type::CLASS,
                    optional("contracts.customer_name"),
                ),
                ("name", text_type::CLASS, name),
                (
                    "comment",
                    textarea_type::CLASS,
                    optional("contracts.comment"),
                ),
                ("start", DATE_PICKER_TYPE, detail(day("contracts.start"))),
                ("end", DATE_PICKER_TYPE, day("contracts.end")),
                ("visible", YES_NO_TYPE, label("contracts.visible")),
                ("price", money_type::CLASS, detail(price)),
                ("termMonths", integer_type::CLASS, detail(term)),
                (
                    "lastInvoiceDate",
                    DATE_PICKER_TYPE,
                    day("contracts.last_invoice_date"),
                ),
                (
                    "invoiceByEmail",
                    YES_NO_TYPE,
                    label("contracts.invoice_by_email"),
                ),
            ],
        )?;
        if is_on(options, INCLUDE_LICENSE) {
            add_all(builder, [license_choice()])?;
        }
        let mut duplicate = optional("contracts.allow_duplicate");
        duplicate.insert("mapped", false.into());
        add_all(
            builder,
            [("allowDuplicate", checkbox_type::CLASS, duplicate)],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, INCLUDE_LICENSE, &["bool"], false)?;
        define(resolver, REQUIRE_DETAILS, &["bool"], true)?;
        define(resolver, DATE_FORMAT, &["string", "null"], Value::Null)?;
        let attributes = php_array!["data-form-event" => "kimai.contractUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", CONTRACT.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "contracts_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `LicenseEditForm`.
struct LicenseForm;

impl FormTypeInterface for LicenseForm {
    fn class(&self) -> &'static str {
        LICENSE_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let name = php_array![
            "label" => "name",
            "attr" => php_array!["autofocus" => "autofocus"],
        ];
        let mut price = optional("contracts.purchase_price");
        price.insert("scale", 2.into());
        // As in Symfony 6.4, the old currencies are in the list too.
        let currency = php_array![
            "label" => "currency",
            "active_at" => Value::Null,
            "legal_tender" => Value::Null,
            "preferred_choices" => php_array!["EUR", "USD"],
        ];
        let mut term = optional("contracts.term_months");
        term.insert("help", "contracts.license_term.help".into());
        let day = |label: &str| optional_day(options, label);
        add_all(
            builder,
            [
                ("name", text_type::CLASS, name),
                ("vendor", text_type::CLASS, optional("contracts.vendor")),
                ("purchasePrice", number_type::CLASS, price),
                ("currency", currency_type::CLASS, currency),
                ("termMonths", integer_type::CLASS, term),
                (
                    "renewalDate",
                    DATE_PICKER_TYPE,
                    day("contracts.renewal_date"),
                ),
                (
                    "cancelledDate",
                    DATE_PICKER_TYPE,
                    day("contracts.cancelled_date"),
                ),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, DATE_FORMAT, &["string", "null"], Value::Null)?;
        let attributes = php_array!["data-form-event" => "kimai.contractLicenseUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", LICENSE.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "contracts_license_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ContractApiEditForm`: it also has the fields that keep the data of an
/// import.
struct ContractApiForm;

impl FormTypeInterface for ContractApiForm {
    fn class(&self) -> &'static str {
        CONTRACT_API_FORM
    }

    fn get_parent(&self) -> Option<String> {
        Some(CONTRACT_FORM.to_owned())
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let created = php_array![
            "required" => false,
            "widget" => "single_text",
            "html5" => false,
            "format" => option(options, DATE_TIME_FORMAT),
        ];
        add_all(
            builder,
            [
                ("createdAt", date_time_type::CLASS, created),
                (
                    "externalId",
                    text_type::CLASS,
                    php_array!["required" => false],
                ),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                (INCLUDE_LICENSE, true.into()),
                (REQUIRE_DETAILS, false.into()),
                (DATE_TIME_FORMAT, "yyyy-MM-dd'T'HH:mm:ss".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `LicenseApiEditForm`.
struct LicenseApiForm;

impl FormTypeInterface for LicenseApiForm {
    fn class(&self) -> &'static str {
        LICENSE_API_FORM
    }

    fn get_parent(&self) -> Option<String> {
        Some(LICENSE_FORM.to_owned())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ContractToolbarForm`.
struct ContractSearchForm;

impl FormTypeInterface for ContractSearchForm {
    fn class(&self) -> &'static str {
        CONTRACT_SEARCH_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let choices: PhpArray = Due::CHOICES
            .into_iter()
            .map(|(label, value)| (label, Value::from(value)))
            .collect();
        let mut due = optional("contracts.due");
        due.insert("choices", choices.into());
        let customer = php_array!["required" => false];
        let visibility = php_array!["label" => "contracts.visible"];
        add_all(
            builder,
            [
                ("searchTerm", SEARCH_TERM_TYPE, PhpArray::new()),
                ("customer", CUSTOMER_TYPE, customer),
                ("visibility", VISIBILITY_TYPE, visibility),
                ("due", choice_type::CLASS, due),
                (
                    "dueUntil",
                    DATE_PICKER_TYPE,
                    optional("contracts.due_until"),
                ),
                (
                    "termMonths",
                    integer_type::CLASS,
                    optional("contracts.term_months"),
                ),
            ],
        )?;
        if is_on(options, INCLUDE_LICENSE) {
            add_all(builder, [license_choice()])?;
        }
        // `ContractQuery::ORDER_ALLOWED`.
        add_page_and_order(
            builder,
            [
                ("customer", "customer"),
                ("name", "name"),
                ("description", "comment"),
                ("contracts.start", "start"),
                ("contracts.end", "end"),
                ("contracts.price", "price"),
                ("contracts.term_months", "term_months"),
                ("contracts.last_invoice_date", "last_invoice_date"),
                ("contracts.due_date", "due_date"),
                ("created_at", "created_at"),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, INCLUDE_LICENSE, &["bool"], false)?;
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the search form for a new query.
pub(crate) fn search_data(query: &ContractQuery) -> Value {
    let mut data = base_data(&query.base);
    data.insert("visibility", query.visibility.value().into());
    for name in ["customer", "due", "dueUntil", "termMonths", "license"] {
        data.insert(name, Value::Null);
    }
    StdClass::object(data)
}

/// Puts the submitted data in the query.
pub(crate) fn apply(form: &FormRef, query: &mut ContractQuery) -> Result<(), Error> {
    let values = valid_values(form)?;
    apply_base(&values, &mut query.base);
    if let Some(visibility) = Visibility::from_value(to_int(&option(&values, "visibility"))) {
        query.visibility = visibility;
    }
    let entity = |name: &str| option(&values, name).as_object().map(id).transpose();
    query.customer = entity("customer")?;
    query.license = entity("license")?;
    query.due = Due::from_value(&text_option(&values, "due"));
    query.due_until = date_of(&option(&values, "dueUntil"));
    let term = option(&values, "termMonths");
    query.term_months = (!term.is_null()).then(|| to_int(&term));
    Ok(())
}

/// `LicenseToolbarForm`.
struct LicenseSearchForm;

impl FormTypeInterface for LicenseSearchForm {
    fn class(&self) -> &'static str {
        LICENSE_SEARCH_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        builder.add("searchTerm".into(), Some(SEARCH_TERM_TYPE), PhpArray::new())?;
        // `LicenseQuery::ORDER_ALLOWED`.
        add_page_and_order(
            builder,
            [
                ("name", "name"),
                ("contracts.vendor", "vendor"),
                ("contracts.purchase_price", "purchase_price"),
                ("contracts.term_months", "term_months"),
                ("contracts.renewal_date", "renewal_date"),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The same for the search of the licences.
pub(crate) fn license_search_data(query: &BaseQuery) -> Value {
    StdClass::object(base_data(query))
}

/// Puts the submitted data in the query of the licences.
pub(crate) fn apply_license(form: &FormRef, query: &mut BaseQuery) -> Result<(), Error> {
    apply_base(&valid_values(form)?, query);
    Ok(())
}
