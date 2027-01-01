//! `Form/`: the filters of the page and the payments of an invoice.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::date_range::DATE_RANGE_TYPE;
use kimai_rs::form::{define, option, set_defaults};
use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    choice_type, collection_type, date_type, money_type, text_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::comparisons::PositiveOrZero;
use symfony_validator::validator::ConstraintObject;

use crate::filter::{EXCLUDE, Filter, ONLY, regex_error};

/// `RevenueForm::class`.
pub(crate) const REVENUE_FORM: &str = "KimaiPlugin\\RevenueBundle\\Form\\RevenueForm";
const FILTER_TYPE: &str = "KimaiPlugin\\RevenueBundle\\Form\\RevenueFilterType";
/// `PaymentListType::class`.
pub(crate) const PAYMENT_LIST_TYPE: &str = "KimaiPlugin\\RevenueBundle\\Form\\PaymentListType";
const PAYMENT_TYPE: &str = "KimaiPlugin\\RevenueBundle\\Form\\PaymentType";
/// `InvoiceDownloadType::class`.
pub(crate) const DOWNLOAD_TYPE: &str = "KimaiPlugin\\RevenueBundle\\Form\\InvoiceDownloadType";

/// The names of the options for the lists.
pub(crate) const STATUS_CHOICES: &str = "status_choices";
pub(crate) const USER_CHOICES: &str = "user_choices";

/// `AmountListener::normalize($value)`: a typed amount for the field. Without
/// it, "1.190" would be 1.19 in German.
fn normalized(value: &str) -> Result<String, Thrown> {
    let clean = Pcre::new(br"/[\s\x{00A0}\x{202F}\p{Sc}]+/u").map_err(regex_error)?;
    let clean = clean.replace(value.as_bytes(), b"").map_err(regex_error)?;
    let clean = String::from_utf8_lossy(&clean).into_owned();
    let is_like = |pattern: &str| {
        let pattern = Pcre::new(pattern.as_bytes()).map_err(regex_error)?;
        pattern.is_match(clean.as_bytes()).map_err(regex_error)
    };
    // 1.234 | 1.234,5 | 1.234.567,89
    if is_like(r"/^-?\d{1,3}(\.\d{3})+(,\d{1,2})?$/")? {
        return Ok(clean.replace('.', "").replace(',', "."));
    }
    // 1,234 | 1,234.5 | 1,234,567.89
    if is_like(r"/^-?\d{1,3}(,\d{3})+(\.\d{1,2})?$/")? {
        return Ok(clean.replace(',', ""));
    }
    // 1234 | 1234,5 | 1234.56
    if is_like(r"/^-?\d+([.,]\d{1,2})?$/")? {
        return Ok(clean.replace(',', "."));
    }
    // The field refuses all others.
    Ok(if clean.is_empty() {
        clean
    } else {
        format!("{clean} ?")
    })
}

/// A field for an amount with `AmountListener`.
fn add_amount(
    builder: &dyn FormBuilderInterface,
    name: &str,
    options: PhpArray,
) -> Result<(), Error> {
    builder.add(name.into(), Some(money_type::CLASS), options)?;
    let listener = form_event::listener(|event| {
        if let Value::String(value) = event.get_data() {
            event.set_data(normalized(&value.to_string_lossy())?.into())?;
        }
        Ok(())
    });
    let field = builder.get(name)?;
    field.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
}

/// `RevenueFilterType`.
pub(crate) struct FilterType;

impl FormTypeInterface for FilterType {
    fn class(&self) -> &'static str {
        FILTER_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let mode = |only: &str, exclude: &str| {
            php_array![
                "choices" => php_array![only => ONLY, exclude => EXCLUDE],
                "empty_data" => ONLY,
            ]
        };
        let choice = Some(choice_type::CLASS);
        let modes = mode("revenue.mode.contains", "revenue.mode.contains_not");
        builder.add("commentMode".into(), choice, modes)?;
        let term = php_array!["label" => "revenue.search_in", "required" => false];
        builder.add("comment".into(), Some(text_type::CLASS), term)?;
        let modes = mode("revenue.mode.only", "revenue.mode.exclude");
        builder.add("userMode".into(), choice, modes)?;
        let user = php_array![
            "label" => "revenue.creator",
            "required" => false,
            "placeholder" => "revenue.all_users",
            "choices" => option(options, USER_CHOICES),
            "choice_translation_domain" => false,
        ];
        builder.add("user".into(), choice, user)?;
        let costs = php_array![
            "label" => "revenue.costs",
            "currency" => option(options, "currency"),
            "required" => false,
            "constraints" => ConstraintObject::list(&[Arc::new(PositiveOrZero::new(ZeroComparisonOptions::default()))]),
        ];
        add_amount(builder, "costs", costs)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, USER_CHOICES, &["array"], PhpArray::new())?;
        set_defaults(
            resolver,
            [
                ("allow_extra_fields", true.into()),
                ("currency", "EUR".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `RevenueForm`.
pub(crate) struct RevenueForm;

impl FormTypeInterface for RevenueForm {
    fn class(&self) -> &'static str {
        REVENUE_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        // It has the time zone of the user.
        let range = php_array!["required" => false, "allow_empty" => true];
        builder.add("daterange".into(), Some(DATE_RANGE_TYPE), range)?;
        let status = php_array![
            "label" => "status",
            "required" => false,
            "multiple" => true,
            "expanded" => true,
            "choices" => option(options, STATUS_CHOICES),
            "choice_translation_domain" => false,
        ];
        builder.add("status".into(), Some(choice_type::CLASS), status)?;
        let is_empty = Callable::new(|arguments| {
            let row = arguments.first().and_then(Value::as_array);
            Ok(row.is_none_or(|row| Filter::of(row).is_empty()).into())
        });
        let filters = php_array![
            "entry_type" => FILTER_TYPE,
            "entry_options" => php_array![
                USER_CHOICES => option(options, USER_CHOICES),
                "currency" => option(options, "currency"),
            ],
            "allow_add" => true,
            "allow_delete" => true,
            "required" => false,
            "by_reference" => false,
            "delete_empty" => is_empty.to_value(),
        ];
        builder.add("filters".into(), Some(collection_type::CLASS), filters)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, STATUS_CHOICES, &["array"], PhpArray::new())?;
        define(resolver, USER_CHOICES, &["array"], PhpArray::new())?;
        set_defaults(
            resolver,
            [
                ("csrf_protection", false.into()),
                ("allow_extra_fields", true.into()),
                ("currency", "EUR".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PaymentType`: a row of the payments.
pub(crate) struct PaymentType;

impl FormTypeInterface for PaymentType {
    fn class(&self) -> &'static str {
        PAYMENT_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let date = php_array![
            "label" => "invoice.payment_date",
            "widget" => "single_text",
            "input" => "datetime_immutable",
            "required" => false,
        ];
        builder.add("date".into(), Some(date_type::CLASS), date)?;
        let amount = php_array![
            "label" => "invoice_payment.amount",
            "currency" => option(options, "currency"),
            "required" => false,
        ];
        add_amount(builder, "amount", amount)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [("currency", "EUR".into()), ("label", false.into())],
        )
    }

    fn get_block_prefix(&self) -> String {
        "invoice_payment_row".to_owned()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PaymentListType`.
pub(crate) struct PaymentListType;

impl FormTypeInterface for PaymentListType {
    fn class(&self) -> &'static str {
        PAYMENT_LIST_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(collection_type::CLASS.to_owned())
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        for name in ["invoice_total", "currency"] {
            view.set_var(name, option(options, name));
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        // The form ignores empty rows.
        let is_empty = Callable::new(|arguments| {
            let row = arguments.first().and_then(Value::as_array);
            let has_none = |name| row.is_none_or(|row| option(row, name).is_null());
            Ok((has_none("date") && has_none("amount")).into())
        });
        set_defaults(
            resolver,
            [
                ("currency", "EUR".into()),
                ("entry_type", PAYMENT_TYPE.into()),
                ("allow_add", true.into()),
                ("allow_delete", true.into()),
                ("required", false.into()),
                ("invoice_total", Value::Float(0.0).into()),
                ("delete_empty", is_empty.to_value().into()),
            ],
        )
    }

    fn get_block_prefix(&self) -> String {
        "invoice_payment_list".to_owned()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `InvoiceDownloadType`: the link to the file of the invoice.
pub(crate) struct DownloadType;

impl FormTypeInterface for DownloadType {
    fn class(&self) -> &'static str {
        DOWNLOAD_TYPE
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        view.set_var("invoice", option(options, "invoice"));
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "invoice", &["object"], Value::Null)?;
        set_defaults(
            resolver,
            [
                ("compound", false.into()),
                ("mapped", false.into()),
                ("required", false.into()),
                ("label", false.into()),
            ],
        )
    }

    fn get_block_prefix(&self) -> String {
        "invoice_payment_download".to_owned()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
