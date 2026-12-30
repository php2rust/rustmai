//! `src/Form/Toolbar/TimesheetToolbarForm.php`: the search form of the lists
//! with timesheet records.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{add_page_and_order, apply_base, base_data, is_valid, set_toolbar_defaults};
use crate::doctrine::entity::id_of;
use crate::form::date_range::{DATE_RANGE_TYPE, DateRange};
use crate::form::search::{BILLABLE_SEARCH_TYPE, SEARCH_TERM_TYPE};
use crate::form::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE, TAGS_TYPE};
use crate::form::{FormContext, option, query};
use crate::repository::choices;
use crate::repository::query::{State, TimesheetQuery};
use crate::timesheet::record::elements;

/// `TimesheetToolbarForm::class`.
pub const TIMESHEET_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\TimesheetToolbarForm";

/// `TimesheetQuery::STATE_ALL` and the other states.
const STATE_ALL: i64 = 1;
const STATE_RUNNING: i64 = 2;
const STATE_STOPPED: i64 = 3;
const STATE_EXPORTED: i64 = 4;
const STATE_NOT_EXPORTED: i64 = 5;

/// `TimesheetQuery::TIMESHEET_ORDER_ALLOWED`.
const ORDER_COLUMNS: [&str; 11] = [
    "begin",
    "end",
    "duration",
    "rate",
    "hourlyRate",
    "customer",
    "project",
    "activity",
    "description",
    "billable",
    "exported",
];

/// The ids that a field of the submitted data has.
fn submitted_ids(data: &Value, name: &str) -> Vec<i64> {
    let Value::Array(data) = data else {
        return Vec::new();
    };
    match option(data, name) {
        Value::Null => Vec::new(),
        Value::Array(ids) => ids.values().map(to_int).collect(),
        Value::String(text) if text.is_empty() => Vec::new(),
        id => vec![to_int(&id)],
    }
}

/// Replaces the three empty select boxes by those for the submitted data.
/// Each one depends on the selection in the others.
fn add_entities(context: &Arc<FormContext>, event: &FormEvent) -> Result<(), Error> {
    let data = event.get_data();
    let customers = submitted_ids(data, "customers");
    let projects = submitted_ids(data, "projects");
    let activities = submitted_ids(data, "activities");
    let form = event.get_form();

    let (chosen_customers, chosen_projects) = (customers.clone(), projects.clone());
    let builder = query(context, move |context| {
        choices::customers(
            context.database.manager()?,
            &context.viewer,
            &customers,
            None,
        )
    });
    let options = php_array![
        "multiple" => true,
        "required" => false,
        "project_enabled" => "customers[]",
        "project_select" => "projects",
        "end_date_param" => "%daterange%",
        "start_date_param" => "%daterange%",
        "ignore_date" => true,
        "query_builder" => builder,
    ];
    form.add("customers".into(), Some(CUSTOMER_TYPE), &options)?;

    let builder = query(context, move |context| {
        let manager = context.database.manager()?;
        choices::projects(manager, &context.viewer, &projects, &chosen_customers, None)
    });
    let options = php_array![
        "multiple" => true,
        "required" => false,
        "activity_enabled" => "projects[]",
        "activity_select" => "activities",
        "ignore_date" => true,
        "query_builder" => builder,
    ];
    form.add("projects".into(), Some(PROJECT_TYPE), &options)?;

    let builder = query(context, move |context| {
        let database = &context.database;
        choices::activities_of(database, &context.viewer, &activities, &chosen_projects)
    });
    let options = php_array![
        "multiple" => true,
        "required" => false,
        "query_builder" => builder,
    ];
    form.add("activities".into(), Some(ACTIVITY_TYPE), &options)
}

/// `TimesheetToolbarForm`.
pub struct TimesheetToolbarForm(Arc<FormContext>);

impl TimesheetToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for TimesheetToolbarForm {
    fn class(&self) -> &'static str {
        TIMESHEET_TOOLBAR_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        // These three only keep the position in the form.
        let empty = || php_array!["choices" => PhpArray::new(), "multiple" => true];
        let mut optional = empty();
        optional.insert("required", false.into());
        let state = php_array![
            "all" => STATE_ALL,
            "entryState.running" => STATE_RUNNING,
            "entryState.stopped" => STATE_STOPPED,
        ];
        let exported = php_array![
            "all" => STATE_ALL,
            "yes" => STATE_EXPORTED,
            "no" => STATE_NOT_EXPORTED,
        ];
        let fields = [
            ("searchTerm", SEARCH_TERM_TYPE, PhpArray::new()),
            (
                "daterange",
                DATE_RANGE_TYPE,
                php_array!["required" => false, "allow_empty" => true],
            ),
            ("customers", CUSTOMER_TYPE, empty()),
            ("projects", PROJECT_TYPE, empty()),
            ("activities", ACTIVITY_TYPE, optional),
            (
                "tags",
                TAGS_TYPE,
                php_array!["required" => false, "allow_create" => false],
            ),
            (
                "state",
                choice_type::CLASS,
                php_array!["label" => "entryState", "choices" => state],
            ),
            ("billable", BILLABLE_SEARCH_TYPE, PhpArray::new()),
            (
                "exported",
                choice_type::CLASS,
                php_array!["label" => "exported", "choices" => exported],
            ),
        ];
        for (name, class, options) in fields {
            builder.add(name.into(), Some(class), options)?;
        }
        add_page_and_order(builder, ORDER_COLUMNS.map(|name| (name, name)))?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| add_entities(&context, event));
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &TimesheetQuery) -> Value {
    let mut data = base_data(&query.base);
    for (name, value) in [
        ("daterange", Value::new_object(DateRange::default())),
        ("customers", PhpArray::new().into()),
        ("projects", PhpArray::new().into()),
        ("activities", PhpArray::new().into()),
        ("tags", PhpArray::new().into()),
        ("state", STATE_ALL.into()),
        ("billable", Value::Null),
        ("exported", STATE_ALL.into()),
    ] {
        data.insert(name, value);
    }
    StdClass::object(data)
}

/// The ids that are selected in a field.
fn selected_ids(field: &FormRef) -> Result<Vec<i64>, Error> {
    Ok(match field.get_view_data()? {
        Value::Array(ids) => ids.values().map(to_int).collect(),
        _ => Vec::new(),
    })
}

/// The ids of the tags, which come from a select box or from a text.
fn tag_ids(tags: &Value) -> Result<Vec<i64>, Error> {
    let tags = match tags {
        Value::Array(tags) => tags
            .values()
            .filter_map(Value::as_object)
            .cloned()
            .collect(),
        Value::Object(_) => elements(tags)?,
        _ => Vec::new(),
    };
    let mut ids = Vec::new();
    for tag in &tags {
        ids.extend(id_of(tag)?);
    }
    Ok(ids)
}

/// Puts the submitted data in the query. A field with an error keeps its
/// default value (`resetByFormError()`).
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut TimesheetQuery) -> Result<(), Error> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        if !is_valid(&field)? {
            continue;
        }
        match name.as_str() {
            "customers" => query.customers = selected_ids(&field)?,
            "projects" => query.projects = selected_ids(&field)?,
            "activities" => query.activities = selected_ids(&field)?,
            "tags" => query.tags = tag_ids(&field.get_data()?)?,
            _ => values.insert(name.as_str(), field.get_data()?),
        }
    }

    let number = |name: &str| to_int(&option(&values, name));
    apply_base(&values, &mut query.base);
    let range = DateRange::of(&option(&values, "daterange")).unwrap_or_default();
    query.begin = range.begin;
    query.end = range.end;
    query.state = match number("state") {
        STATE_RUNNING => Some(State::Running),
        STATE_STOPPED => Some(State::Stopped),
        _ => None,
    };
    query.is_exported = match number("exported") {
        STATE_EXPORTED => Some(true),
        STATE_NOT_EXPORTED => Some(false),
        _ => None,
    };
    query.is_billable = match option(&values, "billable") {
        Value::Bool(is_billable) => Some(is_billable),
        _ => None,
    };
    Ok(())
}
