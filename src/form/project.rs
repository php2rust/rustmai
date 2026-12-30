//! `src/Form/ProjectEditForm.php`, `ProjectTeamPermissionForm.php`,
//! `ProjectCommentForm.php` and `ProjectRateForm.php`: the forms for one
//! project.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{text_type, textarea_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::{
    DataForm, add_common_fields, add_first_teams, add_invoice_text, add_message, add_teams,
};
use super::fields::{DATE_PICKER_TYPE, YES_NO_TYPE};
use super::rate::add_rate_fields;
use super::select::CUSTOMER_TYPE;
use super::{FormContext, define, option, query, set_defaults};
use crate::doctrine::entity::{id, id_of, read, related};
use crate::doctrine::mapping::{PROJECT, PROJECT_COMMENT, PROJECT_RATE};
use crate::repository::choices;

/// `ProjectEditForm::class`.
pub const PROJECT_EDIT_FORM: &str = "App\\Form\\ProjectEditForm";
/// `ProjectTeamPermissionForm::class`.
pub const PROJECT_TEAM_PERMISSION_FORM: &str = "App\\Form\\ProjectTeamPermissionForm";
/// `ProjectCommentForm::class`.
pub const PROJECT_COMMENT_FORM: &str = "App\\Form\\ProjectCommentForm";
/// `ProjectRateForm::class`.
pub const PROJECT_RATE_FORM: &str = "App\\Form\\ProjectRateForm";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(ProjectEditForm(Arc::clone(context))),
        Arc::new(DataForm {
            class: PROJECT_TEAM_PERMISSION_FORM,
            data_class: PROJECT,
            token: "admin_project_teams_edit",
            event: "kimai.projectTeamUpdate",
            build: add_teams,
        }),
        Arc::new(DataForm {
            class: PROJECT_COMMENT_FORM,
            data_class: PROJECT_COMMENT,
            token: "admin_project_comment",
            event: "kimai.projectComment",
            build: add_message,
        }),
        Arc::new(DataForm {
            class: PROJECT_RATE_FORM,
            data_class: PROJECT_RATE,
            token: "admin_project_rate_edit",
            event: "kimai.projectUpdate",
            build: add_rate,
        }),
    ]
}

/// `ProjectEditForm`.
struct ProjectEditForm(Arc<FormContext>);

/// The fields for the name, the description and the order.
fn add_texts(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    // A browser counts the characters in another way than the rules, so the
    // name has no limit in the page.
    let name = php_array![
        "label" => "name",
        "attr" => php_array!["autofocus" => "autofocus"],
    ];
    builder.add("name".into(), Some(text_type::CLASS), name)?;
    let number = php_array![
        "label" => "project_number",
        "required" => false,
        "attr" => php_array!["maxlength" => 10],
    ];
    builder.add("number".into(), Some(text_type::CLASS), number)?;
    let comment = php_array!["label" => "description", "required" => false];
    builder.add("comment".into(), Some(textarea_type::CLASS), comment)?;
    add_invoice_text(builder)?;
    let order = php_array!["label" => "orderNumber", "required" => false];
    builder.add("orderNumber".into(), Some(text_type::CLASS), order)?;
    Ok(())
}

/// The fields for the days. The API has a format that is not that of the user.
fn add_dates(builder: &dyn FormBuilderInterface, format: &Value) -> Result<(), Error> {
    let add = |name: &str, mut options: PhpArray| {
        if !format.is_null() {
            options.insert("format", format.clone());
        }
        let class = Some(DATE_PICKER_TYPE);
        builder.add(name.into(), class, options).map(drop)
    };
    for (name, label, help, time) in [
        ("orderDate", "orderDate", Value::Null, "start"),
        (
            "start",
            "project_start",
            "help.project_start".into(),
            "start",
        ),
        ("end", "project_end", "help.project_end".into(), "end"),
    ] {
        let options = php_array![
            "label" => label,
            "help" => help,
            "required" => false,
            "force_time" => time,
        ];
        add(name, options)?;
    }
    // A day of the calendar, without a time zone.
    let locked_until = php_array![
        "label" => "project_locked_until",
        "help" => "help.project_locked_until",
        "required" => false,
        "input" => "datetime_immutable",
    ];
    add("lockedUntil", locked_until)
}

impl ProjectEditForm {
    /// The field for the customer. A project keeps a customer that is hidden.
    fn add_customer(
        &self,
        builder: &dyn FormBuilderInterface,
        is_new: bool,
        customer: Option<&Object>,
    ) -> Result<(), Error> {
        let selected: Vec<i64> = customer.map(id).transpose()?.into_iter().collect();
        let customers = query(&self.0, move |context| {
            let manager = context.database.manager()?;
            choices::customers(manager, &context.viewer, &selected, None)
        });
        let placeholder = if is_new && customer.is_none() {
            Value::from("")
        } else {
            Value::Bool(false)
        };
        let options = php_array!["placeholder" => placeholder, "query_builder" => customers];
        builder.add("customer".into(), Some(CUSTOMER_TYPE), options)?;
        Ok(())
    }
}

impl FormTypeInterface for ProjectEditForm {
    fn class(&self) -> &'static str {
        PROJECT_EDIT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let (is_new, customer) = match option(options, "data") {
            Value::Object(project) => (id_of(&project)?.is_none(), related(&project, "customer")?),
            _ => (true, None),
        };
        let currency = match &customer {
            Some(customer) => read(customer, "currency")?,
            None => Value::Null,
        };
        add_texts(builder)?;
        add_dates(builder, &option(options, "date_format"))?;
        self.add_customer(builder, is_new, customer.as_ref())?;
        let global = php_array!["label" => "globalActivities", "help" => "help.globalActivities"];
        builder.add("globalActivities".into(), Some(YES_NO_TYPE), global)?;
        if is_new {
            add_first_teams(builder)?;
        }
        add_common_fields(builder, options, currency)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "date_format", &["string", "null"], Value::Null)?;
        let attributes = php_array!["data-form-event" => "kimai.projectUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", PROJECT.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_project_edit".into()),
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

/// The fields of `ProjectRateForm`.
fn add_rate(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    let customer = match option(options, "data") {
        Value::Object(rate) => match related(&rate, "project")? {
            Some(project) => related(&project, "customer")?,
            None => None,
        },
        _ => None,
    };
    let currency = match customer {
        Some(customer) => read(&customer, "currency")?,
        None => Value::Null,
    };
    add_rate_fields(builder, &currency)
}
