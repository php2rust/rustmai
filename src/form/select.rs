//! `src/Form/Type/{Customer,Project,Activity,Tags}*Type.php`: the select
//! boxes with entities.
//!
//! The caller gives the option `query_builder`, because each form selects
//! other entities.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_doctrine_bridge::form::values::QueryBuilderObject;
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::{DefaultValue, OptionsResolver};

use super::fields::TAGS_INPUT_TYPE;
use super::timesheet::current_projects;
use super::{CREATE_TAG, FormContext, is_on, merge_attributes, query, set_defaults};
use crate::color;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read, read_text, related, text};
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG};
use crate::repository::{choices, tag};

/// `CustomerType::class`.
pub const CUSTOMER_TYPE: &str = "App\\Form\\Type\\CustomerType";
/// `ProjectType::class`.
pub const PROJECT_TYPE: &str = "App\\Form\\Type\\ProjectType";
/// `ActivityType::class`.
pub const ACTIVITY_TYPE: &str = "App\\Form\\Type\\ActivityType";
/// `TagsSelectType::class`.
const TAGS_SELECT_TYPE: &str = "App\\Form\\Type\\TagsSelectType";
/// `TagsType::class`.
pub const TAGS_TYPE: &str = "App\\Form\\Type\\TagsType";

/// `VisibilityInterface::SHOW_VISIBLE`.
const SHOW_VISIBLE: i64 = 1;

/// The types of this file.
///
/// # Errors
///
/// The database does not answer.
pub fn types(context: &Arc<FormContext>) -> Result<Vec<FormTypeRef>, Thrown> {
    Ok(vec![
        Arc::new(CustomerType(Arc::clone(context))),
        Arc::new(ProjectType(Arc::clone(context))),
        Arc::new(ActivityType(Arc::clone(context))),
        Arc::new(TagsSelectType(Arc::clone(context))),
        Arc::new(TagsType {
            can_create: context.permissions.contains(&CREATE_TAG),
            parent: if tag::are_many(&context.database)? {
                TAGS_INPUT_TYPE
            } else {
                TAGS_SELECT_TYPE
            },
        }),
    ])
}

/// A callable that gets an entity.
pub(super) fn of_entity<T: Into<Value>>(
    read: impl Fn(&Object) -> Result<T, Thrown> + Send + Sync + 'static,
) -> DefaultValue {
    let callable = Callable::new(move |arguments| match arguments.first() {
        Some(Value::Object(entity)) => Ok(read(entity)?.into()),
        _ => Err(Error::php(Thrown::new(
            "TypeError",
            "The choice is not an entity.",
            0,
        ))),
    });
    DefaultValue::from(callable.to_value())
}

/// The attribute with the name of the setting for the texts.
fn add_pattern(view: &FormViewRef, pattern: &str) {
    merge_attributes(view, [("data-option-pattern", Value::from(pattern))]);
}

/// The currency of a customer.
fn currency(customer: Option<&Object>) -> Result<Value, Thrown> {
    customer.map_or(Ok(Value::Null), |customer| read(customer, "currency"))
}

/// The parameter that a script fills, and its value `%name%`. The option has
/// the name, or it is only true.
fn parameter(option: &Value, usual: &str) -> (String, Value) {
    let name = match option {
        Value::String(name) => name.to_string_lossy().into_owned(),
        _ => usual.to_owned(),
    };
    let value = format!("%{name}%");
    (name, value.into())
}

/// `CustomerType`.
struct CustomerType(Arc<FormContext>);

/// The option `api_data` of `CustomerType`: a customer fills the select box
/// with the projects.
fn projects_of_customer(
    options: &OptionsResolver,
) -> Result<Value, symfony_options_resolver::Error> {
    let name = options.offset_get("project_enabled")?;
    if matches!(name, Value::Bool(false)) {
        return Ok(Value::Array(PhpArray::new()));
    }
    let mut empty = php_array!["visible" => SHOW_VISIBLE];
    if options.offset_get("ignore_date")?.is_truthy() {
        empty.insert("ignoreDates", Value::Int(1));
    } else {
        for (parameter, option) in [("start", "start_date_param"), ("end", "end_date_param")] {
            let value = options.offset_get(option)?;
            if value.is_truthy() {
                empty.insert(parameter, value);
            }
        }
    }
    let mut parameters = PhpArray::new();
    let (key, value) = parameter(&name, "customer");
    parameters.insert(key.as_str(), value);
    for (key, value) in &empty {
        parameters.insert(key.clone(), value.clone());
    }
    Ok(Value::Array(php_array![
        "reload" => "get_customers",
        "select" => options.offset_get("project_select")?,
        "route" => "get_projects",
        "route_params" => parameters,
        "empty_route_params" => empty,
    ]))
}

impl FormTypeInterface for CustomerType {
    fn class(&self) -> &'static str {
        CUSTOMER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let context = Arc::clone(&self.0);
        let customers = query(&self.0, |context| {
            choices::customers(context.database.manager()?, &context.viewer, &[], None)
        });
        set_defaults(
            resolver,
            [
                ("query_builder", customers.into()),
                ("label", "customer".into()),
                ("class", CUSTOMER.into()),
                (
                    "choice_label",
                    of_entity(move |customer| context.labels.customer(customer)),
                ),
                (
                    "choice_attr",
                    of_entity(|customer| {
                        Ok(php_array!["data-currency" => currency(Some(customer))?])
                    }),
                ),
                ("project_enabled", false.into()),
                ("project_select", "project".into()),
                ("start_date_param", "%begin_date%".into()),
                ("end_date_param", "%end_date%".into()),
                ("ignore_date", false.into()),
                ("api_data", DefaultValue::lazy(projects_of_customer)),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        add_pattern(view, &self.0.labels.customer_pattern);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ProjectType`.
struct ProjectType(Arc<FormContext>);

/// The option `api_data` of `ProjectType`: a project fills the select box
/// with the activities.
fn activities_of_project(
    options: &OptionsResolver,
) -> Result<Value, symfony_options_resolver::Error> {
    let name = options.offset_get("activity_enabled")?;
    if matches!(name, Value::Bool(false)) {
        return Ok(Value::Array(PhpArray::new()));
    }
    let mut parameters = PhpArray::new();
    let (key, value) = parameter(&name, "project");
    parameters.insert(key.as_str(), value);
    parameters.insert("visible", Value::Int(SHOW_VISIBLE));
    Ok(Value::Array(php_array![
        "select" => options.offset_get("activity_select")?,
        "route" => "get_activities",
        "route_params" => parameters,
        "empty_route_params" => php_array!["globals" => "true", "visible" => SHOW_VISIBLE],
    ]))
}

impl FormTypeInterface for ProjectType {
    fn class(&self) -> &'static str {
        PROJECT_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let (context, groups) = (Arc::clone(&self.0), Arc::clone(&self.0));
        let projects = current_projects(&self.0, Vec::new(), Vec::new());
        set_defaults(
            resolver,
            [
                ("query_builder", projects.into()),
                ("label", "project".into()),
                ("class", PROJECT.into()),
                (
                    "choice_label",
                    of_entity(move |project| context.labels.project(project)),
                ),
                (
                    "choice_attr",
                    of_entity(|project| {
                        let Some(customer) = related(project, "customer")? else {
                            return Ok(PhpArray::new());
                        };
                        Ok(php_array![
                            "data-customer" => id(&customer)?,
                            "data-currency" => currency(Some(&customer))?,
                        ])
                    }),
                ),
                (
                    "group_by",
                    of_entity(move |project| match related(project, "customer")? {
                        Some(customer) => groups.labels.customer(&customer).map(Value::from),
                        None => Ok(Value::Null),
                    }),
                ),
                ("activity_enabled", false.into()),
                ("activity_select", "activity".into()),
                ("ignore_date", false.into()),
                ("api_data", DefaultValue::lazy(activities_of_project)),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        add_pattern(view, &self.0.labels.project_pattern);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ActivityType`.
struct ActivityType(Arc<FormContext>);

impl FormTypeInterface for ActivityType {
    fn class(&self) -> &'static str {
        ACTIVITY_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let (context, groups) = (Arc::clone(&self.0), Arc::clone(&self.0));
        set_defaults(
            resolver,
            [
                ("label", "activity".into()),
                ("class", ACTIVITY.into()),
                (
                    "choice_label",
                    of_entity(move |activity| context.labels.activity(activity)),
                ),
                (
                    "choice_attr",
                    of_entity(|activity| {
                        let Some(project) = related(activity, "project")? else {
                            return Ok(PhpArray::new());
                        };
                        let customer = related(&project, "customer")?;
                        Ok(php_array![
                            "data-project" => id(&project)?,
                            "data-currency" => currency(customer.as_ref())?,
                        ])
                    }),
                ),
                (
                    "group_by",
                    // The script puts choices without a group before the
                    // others, so the global activities have an empty name.
                    of_entity(move |activity| match related(activity, "project")? {
                        Some(project) => groups.labels.project(&project),
                        None => Ok(String::new()),
                    }),
                ),
                ("allow_create", false.into()),
                (
                    "api_data",
                    DefaultValue::lazy(|options| {
                        let is_allowed = options.offset_get("allow_create")?.is_truthy();
                        Ok(Value::Array(if is_allowed {
                            php_array!["create" => "post_activity"]
                        } else {
                            PhpArray::new()
                        }))
                    }),
                ),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        add_pattern(view, &self.0.labels.activity_pattern);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TagsSelectType`.
struct TagsSelectType(Arc<FormContext>);

/// The id of the tag with this id, or else with this name.
fn find_tag(database: &RequestDatabase, tag: &Value) -> Result<Option<Value>, Thrown> {
    if is_numeric(&tag.to_php_string().unwrap_or_default())
        && let Some(id) = tag::known_id(database, tag)?
    {
        return Ok(Some(id));
    }
    tag::id_by_name(database, tag)
}

/// The tags of a text with commas. A link can have this in place of a list.
pub(super) fn tag_names(tags: &PhpString) -> Vec<Value> {
    let tags = tags.to_string_lossy();
    let mut unique: Vec<&str> = Vec::new();
    for tag in tags.split(',').map(str::trim) {
        // PHP takes "0" as empty.
        if !matches!(tag, "" | "0") && !unique.contains(&tag) {
            unique.push(tag);
        }
    }
    unique.into_iter().map(Value::from).collect()
}

/// Replaces the names of tags by their ids. An unknown tag is stored
/// (`allow_create`) or removed.
fn to_ids(
    database: &RequestDatabase,
    allow_create: bool,
    event: &mut FormEvent,
) -> Result<(), Error> {
    let tags = match event.get_data() {
        Value::Array(tags) => tags.values().cloned().collect(),
        data @ (Value::String(_) | Value::Int(_)) => {
            tag_names(&data.to_php_string().unwrap_or_default())
        }
        _ => return Ok(()),
    };
    let mut ids = Vec::new();
    for tag in &tags {
        if let Some(id) = find_tag(database, tag)? {
            ids.push(id);
        } else if allow_create {
            let name = text(tag).unwrap_or_default();
            ids.push(read(&tag::create(database, &name)?, "id")?);
        }
    }
    event.set_data(Value::Array(PhpArray::list(ids)))
}

impl FormTypeInterface for TagsSelectType {
    fn class(&self) -> &'static str {
        TAGS_SELECT_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let database = Arc::clone(&self.0.database);
        let allow_create = is_on(options, "allow_create");
        let listener = form_event::listener(move |event| to_ids(&database, allow_create, event));
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 1000)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let database = Arc::clone(&self.0.database);
        let tags = QueryBuilderObject::value(Arc::new(move || choices::tags(database.manager()?)));
        set_defaults(
            resolver,
            [
                ("multiple", true.into()),
                ("class", TAG.into()),
                ("label", "tag".into()),
                ("allow_create", false.into()),
                ("choice_value", of_entity(id)),
                ("choice_label", of_entity(|tag| read_text(tag, "name"))),
                (
                    "choice_attr",
                    of_entity(|tag| {
                        let color = text(&read(tag, "color")?);
                        let name = read_text(tag, "name")?;
                        let color = color.unwrap_or_else(|| color::for_text(&name).to_owned());
                        Ok(php_array!["data-color" => color])
                    }),
                ),
                ("query_builder", tags.into()),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        if is_on(options, "allow_create") {
            merge_attributes(view, [("data-create", Value::from("post_tag"))]);
        }
        merge_attributes(view, [("data-renderer", Value::from("color"))]);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TagsType`: a select box, or a text field when there are too many tags for
/// one.
struct TagsType {
    can_create: bool,
    parent: &'static str,
}

impl FormTypeInterface for TagsType {
    fn class(&self) -> &'static str {
        TAGS_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(self.parent.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("allow_create", self.can_create.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
