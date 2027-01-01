//! `src/Form/ActivityEditForm.php`, `ActivityTeamPermissionForm.php` and
//! `ActivityRateForm.php`: the forms for one activity.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{text_type, textarea_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::{DataForm, add_common_fields, add_first_teams, add_invoice_text, add_teams};
use super::rate::add_rate_fields;
use super::select::PROJECT_TYPE;
use super::{FormContext, option, query, set_defaults};
use crate::doctrine::entity::{id, id_of, read, related};
use crate::doctrine::mapping::{ACTIVITY, ACTIVITY_RATE};
use crate::repository::choices;

/// `ActivityEditForm::class`.
pub const ACTIVITY_EDIT_FORM: &str = "App\\Form\\ActivityEditForm";
/// `ActivityTeamPermissionForm::class`.
pub const ACTIVITY_TEAM_PERMISSION_FORM: &str = "App\\Form\\ActivityTeamPermissionForm";
/// `ActivityRateForm::class`.
pub const ACTIVITY_RATE_FORM: &str = "App\\Form\\ActivityRateForm";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(ActivityEditForm(Arc::clone(context))),
        Arc::new(DataForm {
            class: ACTIVITY_TEAM_PERMISSION_FORM,
            data_class: ACTIVITY,
            token: "admin_activity_teams_edit",
            event: "kimai.activityTeamUpdate",
            build: add_teams,
        }),
        Arc::new(DataForm {
            class: ACTIVITY_RATE_FORM,
            data_class: ACTIVITY_RATE,
            // The original has the name of the form for a customer here.
            token: "admin_customer_rate_edit",
            event: "kimai.activityUpdate",
            build: add_rate,
        }),
    ]
}

/// `ActivityEditForm`.
struct ActivityEditForm(Arc<FormContext>);

/// The customer of the project of an activity. A global activity has none.
fn customer_of(activity: &Object) -> Result<Option<Object>, Error> {
    match related(activity, "project")? {
        Some(project) => Ok(related(&project, "customer")?),
        None => Ok(None),
    }
}

/// The currency of the customer of an activity.
fn currency_of(activity: &Object) -> Result<Value, Error> {
    match customer_of(activity)? {
        Some(customer) => Ok(read(&customer, "currency")?),
        None => Ok(Value::Null),
    }
}

/// The fields for the name and the description.
fn add_texts(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    // A browser counts the characters in another way than the rules, so the
    // name has no limit in the page.
    let name = php_array![
        "label" => "name",
        "attr" => php_array!["autofocus" => "autofocus"],
    ];
    builder.add("name".into(), Some(text_type::CLASS), name)?;
    let number = php_array![
        "label" => "activity_number",
        "required" => false,
        "attr" => php_array!["maxlength" => 10],
    ];
    builder.add("number".into(), Some(text_type::CLASS), number)?;
    let comment = php_array!["label" => "description", "required" => false];
    builder.add("comment".into(), Some(textarea_type::CLASS), comment)?;
    add_invoice_text(builder)
}

impl ActivityEditForm {
    /// The field for the project: the projects of the same customer, with
    /// each date.
    fn add_project(
        &self,
        builder: &dyn FormBuilderInterface,
        activity: Option<&Object>,
    ) -> Result<(), Error> {
        let (project, customer) = match activity {
            Some(activity) => (related(activity, "project")?, customer_of(activity)?),
            None => (None, None),
        };
        let ids = |entity: Option<Object>| -> Result<Vec<i64>, Error> {
            Ok(entity.as_ref().map(id).transpose()?.into_iter().collect())
        };
        let (selected, customers) = (ids(project)?, ids(customer)?);
        let projects = query(&self.0, move |context| {
            let manager = context.database.manager()?;
            choices::with_customers(choices::projects(
                manager,
                &context.viewer,
                &selected,
                &customers,
                None,
                None,
            )?)
        });
        let options = php_array![
            "required" => false,
            "help" => "help.globalActivity",
            "query_builder" => projects,
        ];
        builder.add("project".into(), Some(PROJECT_TYPE), options)?;
        Ok(())
    }
}

impl FormTypeInterface for ActivityEditForm {
    fn class(&self) -> &'static str {
        ACTIVITY_EDIT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let data = option(options, "data");
        let activity = data.as_object();
        let is_new = activity.map(id_of).transpose()?.flatten().is_none();
        let (has_project, currency) = match activity {
            Some(activity) => (
                related(activity, "project")?.is_some(),
                currency_of(activity)?,
            ),
            None => (false, Value::Null),
        };
        add_texts(builder)?;
        // An activity that is global stays global.
        if is_new || has_project {
            self.add_project(builder, activity)?;
        }
        if is_new {
            add_first_teams(builder)?;
        }
        add_common_fields(builder, options, currency)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.activityUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", ACTIVITY.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_activity_edit".into()),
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

/// The fields of `ActivityRateForm`.
fn add_rate(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    let currency = match option(options, "data") {
        Value::Object(rate) => match related(&rate, "activity")? {
            Some(activity) => currency_of(&activity)?,
            None => Value::Null,
        },
        _ => Value::Null,
    };
    add_rate_fields(builder, &currency)
}
