//! `src/Form/Toolbar/InvoiceToolbarForm.php` and
//! `src/Form/Toolbar/InvoiceArchiveToolbarForm.php`: which time records are
//! on an invoice, and the search form of the list with the invoices.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::timesheet::{
    INCLUDE_USER, add_entities, apply as apply_timesheet, fields_without_selection, first_fields,
    ids, people, selected, state_fields, values,
};
use super::{
    CustomerChoice, ProjectDates, add_customers, add_page_and_order, apply_base, base_data,
    is_valid, selected_ids, set_toolbar_defaults,
};
use crate::doctrine::entity::text;
use crate::form::date_range::DateRange;
use crate::form::entity::INVOICE_TEMPLATE_TYPE;
use crate::form::fields::DATE_PICKER_TYPE;
use crate::form::invoice::INVOICE_STATUS_TYPE;
use crate::form::{FormContext, define, is_on, option};
use crate::invoice::model::Query;
use crate::repository::invoice::InvoiceArchiveQuery;

/// `InvoiceToolbarForm::class`.
pub const INVOICE_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\InvoiceToolbarForm";
/// `InvoiceArchiveToolbarForm::class`.
pub const INVOICE_ARCHIVE_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\InvoiceArchiveToolbarForm";

/// `InvoiceArchiveQuery::INVOICE_ARCHIVE_ORDER_ALLOWED`.
const ORDER_COLUMNS: [&str; 4] = ["date", "invoice.number", "status", "total_rate"];

/// `InvoiceToolbarForm`.
pub struct InvoiceToolbarForm(Arc<FormContext>);

impl InvoiceToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for InvoiceToolbarForm {
    fn class(&self) -> &'static str {
        INVOICE_TOOLBAR_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let add = |(name, class, options): (&str, _, _)| {
            builder.add(name.into(), Some(class), options).map(drop)
        };
        fields_without_selection().into_iter().try_for_each(add)?;
        if is_on(options, INCLUDE_USER) {
            people(&self.0)?.into_iter().try_for_each(add)?;
        }
        let [_, _, exported] = state_fields();
        add(exported)?;
        let day = php_array!["required" => true];
        add(("invoiceDate", DATE_PICKER_TYPE, day))?;
        let template = php_array!["required" => true, "placeholder" => Value::Null];
        add(("template", INVOICE_TEMPLATE_TYPE, template))?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            add_entities(&context, event, ProjectDates::Unlimited)
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, INCLUDE_USER, &["bool"], true)?;
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &Query) -> Value {
    let mut fields = values(&query.records);
    let date = query.date.clone().map_or(Value::Null, DateTime::object);
    fields.insert("invoiceDate", date);
    fields.insert("template", Value::Null);
    StdClass::object(fields)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut Query) -> Result<(), Error> {
    apply_timesheet(form, &mut query.records)?;
    // The form has no field for this.
    query.records.is_billable = Some(true);
    for (name, field) in form.all() {
        if !is_valid(&field)? {
            continue;
        }
        match name.as_str() {
            "projects" => query.projects = selected(&field.get_data()?)?,
            "activities" => query.activities = selected(&field.get_data()?)?,
            "invoiceDate" => query.date = date_of(&field.get_data()?),
            "template" => query.template = field.get_data()?.as_object().cloned(),
            _ => {}
        }
    }
    Ok(())
}

/// `InvoiceArchiveToolbarForm`.
pub struct InvoiceArchiveToolbarForm(Arc<FormContext>);

impl InvoiceArchiveToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for InvoiceArchiveToolbarForm {
    fn class(&self) -> &'static str {
        INVOICE_ARCHIVE_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let [search, dates, customers, ..] = first_fields();
        let status = (
            "status",
            INVOICE_STATUS_TYPE,
            php_array!["required" => false],
        );
        let users = people(&self.0)?.into_iter();
        let users = users.filter(|(name, ..)| *name == "users");
        for (name, class, options) in [search, dates, customers, status].into_iter().chain(users) {
            builder.add(name.into(), Some(class), options)?;
        }
        add_page_and_order(builder, ORDER_COLUMNS.map(|name| (name, name)))?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            let customers = CustomerChoice {
                projects: "projects",
                dates: ProjectDates::Unlimited,
                keeps_selected: false,
            };
            add_customers(&context, event, customers)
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

/// The data of the search form for a new query.
pub fn archive_data(query: &InvoiceArchiveQuery) -> Value {
    let mut data = base_data(&query.base);
    let range = DateRange {
        begin: query.begin.clone(),
        end: query.end.clone(),
    };
    data.insert("daterange", Value::new_object(range));
    for name in ["customers", "status", "users"] {
        data.insert(name, PhpArray::new().into());
    }
    StdClass::object(data)
}

/// Puts the submitted data of the search form in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply_archive(form: &FormRef, query: &mut InvoiceArchiveQuery) -> Result<(), Error> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        // Kimai does not reset the users, see the form for time records.
        if name == "users" && field.is_synchronized() {
            query.users = ids(&selected(&field.get_data()?)?)?;
        } else if is_valid(&field)? {
            match name.as_str() {
                "customers" => query.customers = selected_ids(&field)?,
                _ => values.insert(name.as_str(), field.get_data()?),
            }
        }
    }
    apply_base(&values, &mut query.base);
    if let Some(range) = DateRange::of(&option(&values, "daterange")) {
        query.begin = range.begin;
        query.end = range.end;
    }
    if let Value::Array(statuses) = option(&values, "status") {
        query.statuses = statuses.values().filter_map(text).collect();
    }
    Ok(())
}
