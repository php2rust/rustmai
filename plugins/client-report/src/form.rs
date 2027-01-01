//! `Form/SharedReportType.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, TAG, USER};
use kimai_rs::form::fields::DATE_PICKER_TYPE;
use kimai_rs::form::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use kimai_rs::form::{FormContext, query, set_defaults};
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, choice_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use crate::DOMAIN;
use crate::entity::REPORT;
use crate::labels::LANGUAGES;

/// `SharedReportType::class`.
pub(crate) const FORM: &str = "KimaiPlugin\\ClientReportBundle\\Form\\SharedReportType";

pub(crate) struct ReportForm(pub Arc<FormContext>);

/// The entities of a list.
#[derive(Clone, Copy)]
enum List {
    /// All projects, by customer.
    Projects,
    /// The users who are enabled.
    Users,
    /// The visible activities.
    Activities,
    Tags,
}

/// A label that code makes.
fn label(text: fn(&Object) -> Result<String, Thrown>) -> Value {
    Callable::new(move |arguments| match arguments.first() {
        Some(Value::Object(entity)) => Ok(text(entity)?.into()),
        _ => Ok(Value::Null),
    })
    .to_value()
}

fn project_label(project: &Object) -> Result<String, Thrown> {
    let customer = related(project, "customer")?;
    let customer = customer.map(|customer| read_text(&customer, "name"));
    let customer = customer.transpose()?.unwrap_or_default();
    Ok(format!("{customer} - {}", read_text(project, "name")?))
}

impl ReportForm {
    /// A list with more than one selection.
    fn entities(&self, class: &'static str, name: &str, list: List) -> PhpArray {
        let choices = query(&self.0, move |context| {
            let mut builder = context.database.manager()?.create_query_builder();
            builder.select(vec!["s".into()])?.from(class, "s", None)?;
            let order = match list {
                List::Projects => {
                    builder.join("s.customer", "c", None, None, None)?;
                    "c.name ASC, s.name"
                }
                List::Users => {
                    builder
                        .and_where(vec!["s.enabled = :enabled".into()])?
                        .set_parameter("enabled", true, None);
                    "s.alias"
                }
                List::Activities => {
                    builder
                        .and_where(vec!["s.visible = :visible".into()])?
                        .set_parameter("visible", true, None);
                    "s.name"
                }
                List::Tags => "s.name",
            };
            builder.order_by(order, Some("ASC".into()))?;
            Ok(builder)
        });
        let label = match list {
            List::Projects => label(project_label),
            List::Users => label(display_name_of),
            List::Activities | List::Tags => "name".into(),
        };
        php_array![
            "class" => class,
            "multiple" => true,
            "required" => false,
            "label" => format!("form.{name}"),
            "help" => format!("form.{name}.help"),
            "choice_label" => label,
            "query_builder" => choices,
        ]
    }
}

impl FormTypeInterface for ReportForm {
    fn class(&self) -> &'static str {
        FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let project = php_array![
            "required" => false,
            "label" => "form.project",
            "help" => "form.project.help",
            "ignore_date" => true,
        ];
        let customer = php_array!["required" => false, "label" => "form.customer"];
        let day = |label| php_array!["input" => "datetime_immutable", "label" => label];
        let expires = php_array![
            "input" => "datetime_immutable",
            "required" => false,
            "label" => "form.expires_at",
            "help" => "form.expires_at.help",
        ];
        let languages: PhpArray = LANGUAGES
            .iter()
            .map(|(name, locale)| (*name, Value::from(*locale)))
            .collect();
        let locale = php_array![
            "choices" => languages,
            "choice_translation_domain" => false,
            "label" => "form.locale",
        ];
        let optional = |name: &str| {
            php_array![
                "required" => false,
                "label" => format!("form.{name}"),
                "help" => format!("form.{name}.help"),
            ]
        };
        let projects = self.entities(PROJECT, "excluded_projects", List::Projects);
        let users = self.entities(USER, "users", List::Users);
        let activities = self.entities(ACTIVITY, "activities", List::Activities);
        let tags = self.entities(TAG, "tags", List::Tags);
        for (name, class, options) in [
            ("project", PROJECT_TYPE, project),
            ("customer", CUSTOMER_TYPE, customer),
            ("dateStart", DATE_PICKER_TYPE, day("form.date_start")),
            ("dateEnd", DATE_PICKER_TYPE, day("form.date_end")),
            ("excludedProjects", entity_type::CLASS, projects),
            ("users", entity_type::CLASS, users),
            ("activities", entity_type::CLASS, activities),
            ("tags", entity_type::CLASS, tags),
            ("locale", choice_type::CLASS, locale),
            (
                "showNonBillable",
                checkbox_type::CLASS,
                optional("show_non_billable"),
            ),
            ("title", text_type::CLASS, optional("title")),
            ("expiresAt", DATE_PICKER_TYPE, expires),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", REPORT.into()),
                ("translation_domain", DOMAIN.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
