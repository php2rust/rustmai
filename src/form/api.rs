//! `src/Form/API/*.php` for the entities: the forms for the data that a
//! client of the API sends.
//!
//! Some of these forms extend a form of the pages in PHP. Here each one has
//! that form as its parent, so it has the same fields and the same options.
//! The form for a time record is in [`super::timesheet`].

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, date_type, form_type, password_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::activity::{ACTIVITY_EDIT_FORM, ACTIVITY_RATE_FORM};
use super::customer::{CUSTOMER_EDIT_FORM, CUSTOMER_RATE_FORM};
use super::invoice::INVOICE_EDIT_FORM;
use super::project::{PROJECT_EDIT_FORM, PROJECT_RATE_FORM};
use super::tag::TAG_EDIT_FORM;
use super::team::TEAM_EDIT_FORM;
use super::timesheet::TIMESHEET_API_EDIT_FORM;
use super::user::USER_ROLE_TYPE;
use super::user_edit::{USER_CREATE_TYPE, USER_EDIT_TYPE};
use super::{is_on, set_defaults};

/// `CustomerApiEditForm::class`.
pub const CUSTOMER_API_EDIT_FORM: &str = "App\\Form\\API\\CustomerApiEditForm";
/// `ProjectApiEditForm::class`.
pub const PROJECT_API_EDIT_FORM: &str = "App\\Form\\API\\ProjectApiEditForm";
/// `ActivityApiEditForm::class`.
pub const ACTIVITY_API_EDIT_FORM: &str = "App\\Form\\API\\ActivityApiEditForm";
/// `CustomerRateApiForm::class`.
pub const CUSTOMER_RATE_API_FORM: &str = "App\\Form\\API\\CustomerRateApiForm";
/// `ProjectRateApiForm::class`.
pub const PROJECT_RATE_API_FORM: &str = "App\\Form\\API\\ProjectRateApiForm";
/// `ActivityRateApiForm::class`.
pub const ACTIVITY_RATE_API_FORM: &str = "App\\Form\\API\\ActivityRateApiForm";
/// `CommentApiForm::class`.
pub const COMMENT_API_FORM: &str = "App\\Form\\API\\CommentApiForm";
/// `TagApiEditForm::class`.
pub const TAG_API_EDIT_FORM: &str = "App\\Form\\API\\TagApiEditForm";
/// `TeamApiEditForm::class`.
pub const TEAM_API_EDIT_FORM: &str = "App\\Form\\API\\TeamApiEditForm";
/// `UserApiCreateForm::class`.
pub const USER_API_CREATE_FORM: &str = "App\\Form\\API\\UserApiCreateForm";
/// `UserApiEditForm::class`.
pub const USER_API_EDIT_FORM: &str = "App\\Form\\API\\UserApiEditForm";
/// `InvoiceApiEditForm::class`.
pub const INVOICE_API_EDIT_FORM: &str = "App\\Form\\API\\InvoiceApiEditForm";

/// The forms that have the interface `ApiFormInterface`.
pub(super) const API_FORMS: [&str; 13] = [
    TIMESHEET_API_EDIT_FORM,
    CUSTOMER_API_EDIT_FORM,
    PROJECT_API_EDIT_FORM,
    ACTIVITY_API_EDIT_FORM,
    CUSTOMER_RATE_API_FORM,
    PROJECT_RATE_API_FORM,
    ACTIVITY_RATE_API_FORM,
    COMMENT_API_FORM,
    TAG_API_EDIT_FORM,
    TEAM_API_EDIT_FORM,
    USER_API_CREATE_FORM,
    USER_API_EDIT_FORM,
    INVOICE_API_EDIT_FORM,
];

/// A form of the API.
struct ApiForm {
    class: &'static str,
    parent: &'static str,
    /// The options that are on without a value.
    enabled: &'static [&'static str],
    /// Changes the fields of the parent.
    change: fn(&dyn FormBuilderInterface, &PhpArray) -> Result<(), Error>,
}

impl ApiForm {
    /// A form with the fields of its parent.
    const fn new(class: &'static str, parent: &'static str) -> Self {
        Self {
            class,
            parent,
            enabled: &[],
            change: |_, _| Ok(()),
        }
    }

    /// The form for an entity with budgets.
    const fn with_budget(class: &'static str, parent: &'static str) -> Self {
        Self {
            enabled: &["include_budget", "include_time"],
            ..Self::new(class, parent)
        }
    }
}

/// The types of this file.
pub fn types() -> Vec<FormTypeRef> {
    let forms = [
        ApiForm::with_budget(CUSTOMER_API_EDIT_FORM, CUSTOMER_EDIT_FORM),
        ApiForm::with_budget(PROJECT_API_EDIT_FORM, PROJECT_EDIT_FORM),
        ApiForm::with_budget(ACTIVITY_API_EDIT_FORM, ACTIVITY_EDIT_FORM),
        ApiForm::new(CUSTOMER_RATE_API_FORM, CUSTOMER_RATE_FORM),
        ApiForm::new(PROJECT_RATE_API_FORM, PROJECT_RATE_FORM),
        ApiForm::new(ACTIVITY_RATE_API_FORM, ACTIVITY_RATE_FORM),
        ApiForm {
            change: |builder, _| add_comment(builder),
            ..ApiForm::new(COMMENT_API_FORM, form_type::CLASS)
        },
        ApiForm::new(TAG_API_EDIT_FORM, TAG_EDIT_FORM),
        ApiForm {
            // Only a script of the page uses this field.
            change: |builder, _| builder.remove("users").map(drop),
            ..ApiForm::new(TEAM_API_EDIT_FORM, TEAM_EDIT_FORM)
        },
        ApiForm {
            enabled: &["include_roles"],
            change: |builder, options| {
                add_secrets(builder)?;
                add_roles(builder, options)
            },
            ..ApiForm::new(USER_API_CREATE_FORM, USER_CREATE_TYPE)
        },
        ApiForm {
            enabled: &["include_roles"],
            change: add_roles,
            ..ApiForm::new(USER_API_EDIT_FORM, USER_EDIT_TYPE)
        },
        ApiForm {
            change: |builder, _| add_payment_date(builder),
            ..ApiForm::new(INVOICE_API_EDIT_FORM, INVOICE_EDIT_FORM)
        },
    ];
    let forms = forms.map(|form| -> FormTypeRef { Arc::new(form) });
    forms.into()
}

/// The field of `InvoiceApiEditForm`, a `DateApiType`.
fn add_payment_date(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let options = php_array![
        "label" => "invoice.payment_date",
        "required" => false,
        "widget" => "single_text",
        "html5" => true,
    ];
    let class = Some(date_type::CLASS);
    builder.add("paymentDate".into(), class, options).map(drop)
}

/// The fields of `CommentApiForm`.
fn add_comment(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let pinned = php_array!["required" => false];
    builder.add("pinned".into(), Some(checkbox_type::CLASS), pinned)?;
    let message = php_array!["label" => false];
    builder.add("message".into(), Some(textarea_type::CLASS), message)?;
    Ok(())
}

/// The passwords of a new user. A client sends each one only one time.
fn add_secrets(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    builder.remove("plainPassword")?;
    for (name, label, is_required) in [
        ("plainPassword", "password", true),
        ("plainApiToken", "api_token", false),
    ] {
        let options = php_array!["required" => is_required, "label" => label];
        builder.add(name.into(), Some(password_type::CLASS), options)?;
    }
    Ok(())
}

/// The roles that the signed-in user can give to another one.
fn add_roles(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    if !is_on(options, "include_roles") {
        return Ok(());
    }
    let roles = php_array![
        "label" => "roles",
        "required" => false,
        "multiple" => true,
        "expanded" => false,
        "restrict_to_assignable" => true,
    ];
    builder.add("roles".into(), Some(USER_ROLE_TYPE), roles)?;
    Ok(())
}

impl FormTypeInterface for ApiForm {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get_parent(&self) -> Option<String> {
        Some(self.parent.to_owned())
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        (self.change)(builder, options)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for name in self.enabled {
            set_defaults(resolver, [(*name, Value::Bool(true).into())])?;
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
