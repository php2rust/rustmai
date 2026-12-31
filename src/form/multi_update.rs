//! `src/Form/MultiUpdate`: the form for an action on the rows that the user
//! selected in a list, and the form that changes many time records.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpString, Thrown, Value, php_array,
};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{button_type, choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::validator::ConstraintObject;

use super::fields::{
    DESCRIPTION_TYPE, DURATION_TYPE, FIXED_RATE_TYPE, HOURLY_RATE_TYPE, META_FIELDS_TYPE,
    YES_NO_TYPE,
};
use super::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE, TAGS_TYPE};
use super::timesheet::{current_projects, submitted_id};
use super::user::USER_TYPE;
use super::{FormContext, define, is_on, option, query, set_defaults, text_option};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{CUSTOMER, TIMESHEET};
use crate::own_field;
use crate::repository::choices;
use crate::validator::timesheet_multi_update::TimesheetMultiUpdate as Rules;

/// `MultiUpdateTable::class`.
pub const MULTI_UPDATE_TABLE: &str = "App\\Form\\MultiUpdate\\MultiUpdateTable";
/// The name that Symfony makes from the class.
pub const MULTI_UPDATE_NAME: &str = "multi_update_table";
/// `TimesheetMultiUpdate::class`.
pub const TIMESHEET_MULTI_UPDATE: &str = "App\\Form\\MultiUpdate\\TimesheetMultiUpdate";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(MultiUpdateTable(Arc::clone(context))),
        Arc::new(TimesheetMultiUpdate(Arc::clone(context))),
    ]
}

/// The entities whose ids a text has, with commas between them.
fn find_all(database: &RequestDatabase, class: &str, ids: &PhpString) -> Result<Value, Thrown> {
    // PHP takes "0" as empty.
    if matches!(ids.as_bytes(), b"" | b"0") {
        return Ok(PhpArray::new().into());
    }
    let ids = ids.to_string_lossy();
    let ids = PhpArray::list(ids.split(',').map(Value::from));
    let repository = database.manager()?.get_repository(class)?;
    let entities = run_now(repository.find_by(&php_array!["id" => ids], None, None, None))?;
    Ok(PhpArray::list(entities.into_iter().map(Value::Object)).into())
}

/// The ids of entities as a text with commas between them.
fn join_ids(entities: &Value) -> Result<Value, Thrown> {
    let Value::Array(entities) = entities else {
        return Ok("".into());
    };
    let ids = entities.values().filter_map(|entity| match entity {
        Value::Object(entity) => Some(id(entity).map(|id| id.to_string())),
        _ => None,
    });
    let ids = ids.collect::<Result<Vec<_>, Thrown>>()?;
    Ok(ids.join(",").into())
}

/// Adds the hidden field with the ids. The data of the form has the entities.
fn add_entities(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    class: String,
    options: PhpArray,
) -> Result<(), Error> {
    builder.add("entities".into(), Some(hidden_type::CLASS), options)?;
    let context = Arc::clone(context);
    let transformer = CallbackTransformer::new(
        |entities| Ok(join_ids(entities)?),
        move |ids| {
            let ids = ids.to_php_string().unwrap_or_default();
            Ok(find_all(&context.database, &class, &ids)?)
        },
    );
    let field = builder.get("entities")?;
    field.add_model_transformer(Arc::new(transformer), false)
}

/// `MultiUpdateTable`. The option `actions` has the URL for each label, and
/// the option `entity_class` the class of the rows. The browser adds the ids
/// of the rows to the field `entities`.
struct MultiUpdateTable(Arc<FormContext>);

impl FormTypeInterface for MultiUpdateTable {
    fn class(&self) -> &'static str {
        MULTI_UPDATE_TABLE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let ids = php_array![
            "required" => false,
            "attr" => php_array!["class" => "multi_update_ids"],
        ];
        add_entities(&self.0, builder, text_option(options, "entity_class"), ids)?;

        let Value::Array(actions) = option(options, "actions") else {
            return Ok(());
        };
        for (index, (label, url)) in actions.iter().enumerate() {
            let label = String::from_utf8_lossy(&label.bytes()).into_owned();
            let color = if label.to_ascii_lowercase().contains("delete") {
                "btn-danger"
            } else {
                "btn-primary"
            };
            let button = php_array![
                "label" => label,
                "attr" => php_array![
                    "data-href" => url.clone(),
                    "class" => format!("multi_update_table_action {color}"),
                ],
            ];
            let name = format!("action_{index}");
            builder.add(name.as_str().into(), Some(button_type::CLASS), button)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let actions = Value::from(PhpArray::new());
        define(resolver, "actions", &["array"], actions)?;
        define(resolver, "entity_class", &["string"], TIMESHEET)?;
        set_defaults(
            resolver,
            [
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "entities_multiupdate".into()),
                ("data_class", StdClass::CLASS.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TimesheetMultiUpdate`: the values that all selected time records get.
struct TimesheetMultiUpdate(Arc<FormContext>);

/// The radio buttons that add a value to the old one or replace it.
fn append_or_replace() -> PhpArray {
    php_array![
        "label" => false,
        "required" => true,
        "expanded" => true,
        "label_attr" => php_array!["class" => "radio-inline"],
        "choices" => php_array!["append" => false, "replace" => true],
    ]
}

impl TimesheetMultiUpdate {
    /// The fields for the customer, the project and the activity. The user can
    /// select another customer or project, which has other choices.
    fn add_work(&self, builder: &dyn FormBuilderInterface) -> Result<(), Error> {
        let context = &self.0;
        let customers = query(context, |context| {
            choices::customers(context.database.manager()?, &context.viewer, &[], None)
        });
        let customer = php_array![
            "query_builder" => customers,
            "required" => false,
            "placeholder" => "",
            "mapped" => false,
            "project_enabled" => "customer",
        ];
        builder.add("customer".into(), Some(CUSTOMER_TYPE), customer)?;

        let projects = |context: &Arc<FormContext>, selected, customers| {
            php_array![
                "required" => false,
                "placeholder" => "",
                "activity_enabled" => "project",
                "query_builder" => current_projects(context, selected, customers),
            ]
        };
        let mut first = projects(context, Vec::new(), Vec::new());
        let visible = php_array!["visible" => true];
        let repository = context.database.manager()?.get_repository(CUSTOMER)?;
        if run_now(repository.count(&visible))? < 2 {
            first.insert("group_by", Value::Null);
        }
        builder.add("project".into(), Some(PROJECT_TYPE), first)?;

        let activities = |context: &Arc<FormContext>, projects: Vec<i64>| {
            let activities = query(context, move |context| {
                choices::activities_of(&context.database, &context.viewer, &[], &projects)
            });
            php_array!["required" => false, "placeholder" => "", "query_builder" => activities]
        };
        let first = activities(context, Vec::new());
        builder.add("activity".into(), Some(ACTIVITY_TYPE), first)?;

        let context = Arc::clone(context);
        let listener = form_event::listener(move |event| {
            let ids = |name| Vec::from_iter(submitted_id(event, name).filter(|id| *id != 0));
            let (customer, project) = (ids("customer"), ids("project"));
            let mut options = projects(&context, project.clone(), customer);
            options.insert("group_by", Value::Null);
            let form = event.get_form();
            form.add("project".into(), Some(PROJECT_TYPE), &options)?;
            if project.is_empty() {
                return Ok(());
            }
            let options = activities(&context, project);
            form.add("activity".into(), Some(ACTIVITY_TYPE), &options)
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }
}

/// Adds the own fields, and for each a box that tells if the records get its
/// value.
fn add_own_fields(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    let data = values(&option(options, "data"));
    let Some(Value::Array(fields)) = data.get(&Key::from("metaFields")) else {
        return Ok(());
    };
    if fields.is_empty() {
        return Ok(());
    }
    let is_optional = php_array!["fields_required" => false];
    builder.add("metaFields".into(), Some(META_FIELDS_TYPE), is_optional)?;
    let mut choices = PhpArray::new();
    for field in fields.values().filter_map(Value::as_object) {
        let label = own_field::label(field)?;
        choices.insert(label.as_str(), own_field::name(field)?.into());
    }
    let boxes = php_array![
        "choices" => choices,
        "multiple" => true,
        "expanded" => true,
        "label" => "batch_meta_fields",
        "help" => "help.batch_meta_fields",
    ];
    builder.add("updateMeta".into(), Some(choice_type::CLASS), boxes)?;
    Ok(())
}

impl FormTypeInterface for TimesheetMultiUpdate {
    fn class(&self) -> &'static str {
        TIMESHEET_MULTI_UPDATE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        self.add_work(builder)?;
        let optional = php_array!["required" => false];
        let add =
            |name: &str, class, options| builder.add(name.into(), Some(class), options).map(drop);
        add("replaceTags", choice_type::CLASS, append_or_replace())?;
        add("tags", TAGS_TYPE, optional.clone())?;
        add(
            "replaceDescription",
            choice_type::CLASS,
            append_or_replace(),
        )?;
        add("description", DESCRIPTION_TYPE, optional.clone())?;
        if is_on(options, "include_user") {
            add("user", USER_TYPE, optional.clone())?;
        }
        if is_on(options, "include_exported") {
            let exported = php_array![
                "label" => "mark_as_exported",
                "required" => false,
                "choices" => php_array!["yes" => true, "no" => false],
            ];
            add("exported", choice_type::CLASS, exported)?;
        }
        if is_on(options, "include_billable") {
            let billable = php_array![
                "label" => "billable",
                "choices" => php_array!["" => Value::Null, "yes" => true, "no" => false],
            ];
            add("billable", choice_type::CLASS, billable)?;
        }
        if is_on(options, "include_rate") {
            let label = php_array!["label" => "recalculate_rates"];
            add("recalculateRates", YES_NO_TYPE, label)?;
            let rate = php_array!["currency" => Value::Null];
            add("fixedRate", FIXED_RATE_TYPE, rate.clone())?;
            add("hourlyRate", HOURLY_RATE_TYPE, rate)?;
        }
        if self.0.configuration.is_break_time_enabled() {
            let pause = php_array!["label" => "break", "required" => false, "icon" => "break"];
            add("break", DURATION_TYPE, pause)?;
        }
        add_own_fields(builder, options)?;
        add_entities(&self.0, builder, TIMESHEET.to_owned(), optional)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for name in [
            "include_rate",
            "include_exported",
            "include_billable",
            "include_user",
        ] {
            define(resolver, name, &["bool"], false)?;
        }
        let rules = ConstraintObject::list(&[Arc::new(Rules::new())]);
        set_defaults(
            resolver,
            [
                ("constraints", rules.into()),
                ("data_class", StdClass::CLASS.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "timesheet_multiupdate".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `new MultiUpdateTableDTO()`. It is an object, because the validator checks
/// each entity in an array.
pub fn table_data() -> Value {
    StdClass::object(php_array!["entities" => PhpArray::new()])
}

/// `new TimesheetMultiUpdateDTO()` with the selected records, and with the own
/// fields that plugins define for a new record.
pub fn timesheet_data(entities: Value, fields: &[Object]) -> Result<Value, Thrown> {
    let names = fields.iter().map(own_field::name);
    let names = names.collect::<Result<Vec<_>, _>>()?;
    let mut data = php_array![
        "metaFields" => PhpArray::list(fields.iter().cloned().map(Value::Object)),
        "updateMeta" => PhpArray::list(names.into_iter().map(Value::from)),
        "entities" => entities,
        "tags" => PhpArray::new(),
        "replaceTags" => false,
        "replaceDescription" => false,
        "recalculateRates" => false,
    ];
    for name in [
        "project",
        "activity",
        "description",
        "user",
        "exported",
        "billable",
        "fixedRate",
        "hourlyRate",
        "break",
    ] {
        data.insert(name, Value::Null);
    }
    Ok(StdClass::object(data))
}

/// The values of the data of a form.
pub fn values(data: &Value) -> PhpArray {
    data.as_object().map_or_default(|data| data.properties())
}
