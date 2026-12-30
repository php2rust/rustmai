//! `src/Form/CustomerEditForm.php`, `CustomerTeamPermissionForm.php`,
//! `CustomerCommentForm.php` and `CustomerRateForm.php`: the forms for one
//! customer.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    country_type, currency_type, tel_type, text_type, textarea_type, url_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::{
    INVOICE_TEMPLATE_TYPE, MAIL_TYPE, TEAM_TYPE, TIMEZONE_TYPE, USER_LANGUAGE_TYPE,
    add_common_fields,
};
use super::rate::add_rate_fields;
use super::{option, set_defaults};
use crate::doctrine::entity::{id_of, read, read_text, related};
use crate::doctrine::mapping::{CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE};

/// `CustomerEditForm::class`.
pub const CUSTOMER_EDIT_FORM: &str = "App\\Form\\CustomerEditForm";
/// `CustomerTeamPermissionForm::class`.
pub const CUSTOMER_TEAM_PERMISSION_FORM: &str = "App\\Form\\CustomerTeamPermissionForm";

/// `CustomerCommentForm::class`.
pub const CUSTOMER_COMMENT_FORM: &str = "App\\Form\\CustomerCommentForm";
/// `CustomerRateForm::class`.
pub const CUSTOMER_RATE_FORM: &str = "App\\Form\\CustomerRateForm";

/// The types of this file.
pub fn types() -> Vec<FormTypeRef> {
    vec![
        Arc::new(CustomerEditForm),
        Arc::new(CustomerTeamPermissionForm),
        Arc::new(CustomerCommentForm),
        Arc::new(CustomerRateForm),
    ]
}

/// `CustomerEditForm`.
struct CustomerEditForm;

/// Adds fields that can be empty and that only have a label.
fn add_texts<const N: usize>(
    builder: &dyn FormBuilderInterface,
    class: &str,
    fields: [(&str, Value); N],
) -> Result<(), Error> {
    for (name, label) in fields {
        let options = php_array!["label" => label, "required" => false];
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// The fields for the name and the description.
fn add_names(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    // A browser counts the characters in another way than the rules, so the
    // name has no limit in the page.
    let name = php_array![
        "label" => "name",
        "attr" => php_array!["autofocus" => "autofocus"],
    ];
    builder.add("name".into(), Some(text_type::CLASS), name)?;
    let number = php_array![
        "label" => "number",
        "required" => false,
        "attr" => php_array!["maxlength" => 50],
    ];
    builder.add("number".into(), Some(text_type::CLASS), number)?;
    let comment = [("comment", "description".into())];
    add_texts(builder, textarea_type::CLASS, comment)?;
    let texts = [
        ("company", "company".into()),
        ("vatId", "vat_id".into()),
        ("contact", "contact".into()),
    ];
    add_texts(builder, text_type::CLASS, texts)
}

/// The fields for the address. Only an old customer has the one with many
/// lines.
fn add_address(builder: &dyn FormBuilderInterface, has_old_address: bool) -> Result<(), Error> {
    if has_old_address {
        let options = php_array![
            "label" => "address",
            "help" => "address_deprecated",
            "required" => false,
        ];
        builder.add("address".into(), Some(textarea_type::CLASS), options)?;
    }
    let lines = [
        ("addressLine1", "address".into()),
        ("addressLine2", false.into()),
        ("addressLine3", false.into()),
        ("postCode", "postcode".into()),
        ("city", "city".into()),
    ];
    add_texts(builder, text_type::CLASS, lines)?;
    for (name, class) in [
        ("country", country_type::CLASS),
        ("language", USER_LANGUAGE_TYPE),
    ] {
        builder.add(name.into(), Some(class), php_array!["label" => name])?;
    }
    // The form type of the ported Symfony leaves out the old currencies, but
    // that of Symfony 6.4 has them.
    let currency = php_array![
        "label" => "currency",
        "active_at" => Value::Null,
        "legal_tender" => Value::Null,
    ];
    builder.add("currency".into(), Some(currency_type::CLASS), currency)?;
    Ok(())
}

/// The fields for the ways to reach the customer.
fn add_contacts(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    for name in ["phone", "fax", "mobile"] {
        let mut options = php_array![
            "label" => name,
            "required" => false,
            "block_prefix" => "phone",
        ];
        if name != "phone" {
            options.insert("attr", php_array!["icon" => name].into());
        }
        builder.add(name.into(), Some(tel_type::CLASS), options)?;
    }
    let email = php_array!["required" => false];
    builder.add("email".into(), Some(MAIL_TYPE), email)?;
    let homepage = php_array![
        "label" => "homepage",
        "required" => false,
        "block_prefix" => "homepage",
        "default_protocol" => "https",
    ];
    builder.add("homepage".into(), Some(url_type::CLASS), homepage)?;
    let timezone = php_array!["label" => "timezone"];
    builder.add("timezone".into(), Some(TIMEZONE_TYPE), timezone)?;
    Ok(())
}

/// The fields for the invoices.
fn add_invoice(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let text = php_array![
        "label" => "invoiceText",
        "help" => "help.invoiceText",
        "required" => false,
    ];
    builder.add("invoiceText".into(), Some(textarea_type::CLASS), text)?;
    let template = php_array![
        "help" => "help.invoiceTemplate_customer",
        "required" => false,
    ];
    let class = Some(INVOICE_TEMPLATE_TYPE);
    builder.add("invoiceTemplate".into(), class, template)?;
    let email = [("invoiceEmail", "invoice_email".into())];
    add_texts(builder, MAIL_TYPE, email)?;
    let reference = [("buyerReference", "buyerReference".into())];
    add_texts(builder, text_type::CLASS, reference)
}

impl FormTypeInterface for CustomerEditForm {
    fn class(&self) -> &'static str {
        CUSTOMER_EDIT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let (is_new, has_old_address, currency) = match option(options, "data") {
            Value::Object(customer) => (
                id_of(&customer)?.is_none(),
                !read_text(&customer, "address")?.is_empty(),
                read(&customer, "currency")?,
            ),
            _ => (true, false, option(options, "currency")),
        };
        add_names(builder)?;
        add_address(builder, has_old_address)?;
        add_contacts(builder)?;
        add_invoice(builder)?;
        if is_new {
            let teams = php_array![
                "required" => false,
                "multiple" => true,
                "expanded" => false,
                "by_reference" => false,
                "help" => "help.teams",
            ];
            builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
        }
        add_common_fields(builder, options, currency)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.customerUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", CUSTOMER.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_customer_edit".into()),
                ("currency", "EUR".into()),
                ("include_budget", false.into()),
                ("include_time", false.into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `CustomerTeamPermissionForm`: the teams that see the customer.
struct CustomerTeamPermissionForm;

impl FormTypeInterface for CustomerTeamPermissionForm {
    fn class(&self) -> &'static str {
        CUSTOMER_TEAM_PERMISSION_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let teams = php_array!["multiple" => true, "expanded" => true, "by_reference" => false];
        builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.customerTeamUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", CUSTOMER.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_customer_teams_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `CustomerCommentForm`.
struct CustomerCommentForm;

impl FormTypeInterface for CustomerCommentForm {
    fn class(&self) -> &'static str {
        CUSTOMER_COMMENT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let message = php_array!["label" => false];
        builder.add("message".into(), Some(textarea_type::CLASS), message)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.customerComment"];
        set_defaults(
            resolver,
            [
                ("data_class", CUSTOMER_COMMENT.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_customer_comment".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `CustomerRateForm`.
struct CustomerRateForm;

impl FormTypeInterface for CustomerRateForm {
    fn class(&self) -> &'static str {
        CUSTOMER_RATE_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let currency = match option(options, "data") {
            Value::Object(rate) => match related(&rate, "customer")? {
                Some(customer) => read(&customer, "currency")?,
                None => Value::Null,
            },
            _ => Value::Null,
        };
        add_rate_fields(builder, &currency)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.customerUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", CUSTOMER_RATE.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_customer_rate_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
