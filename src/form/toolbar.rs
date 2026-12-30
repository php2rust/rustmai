//! `src/Form/Toolbar/TimesheetToolbarForm.php`: the search form of the lists
//! with timesheet records.
//!
//! The data is an array with the names of the fields. [`data`] and [`apply`]
//! exchange it with a [`TimesheetQuery`].

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::datetime::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use symfony_doctrine_bridge::form::values::QueryBuilderObject;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::date_range::{DATE_RANGE_TYPE, DateRange};
use super::search::{BILLABLE_SEARCH_TYPE, PAGE_SIZE_TYPE, SEARCH_TERM_TYPE};
use super::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE, TAGS_TYPE};
use super::{FormContext, option, set_defaults, text_option};
use crate::doctrine::RequestDatabase;
use crate::repository::choices::{self, ActivityScope};
use crate::repository::query::{Order, State, TimesheetQuery};
use crate::search_term::SearchTerm;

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

/// The option `query_builder`.
fn query(
    context: &Arc<FormContext>,
    build: impl Fn(&FormContext) -> Result<QueryBuilder, Thrown> + Send + Sync + 'static,
) -> Value {
    let context = Arc::clone(context);
    QueryBuilderObject::value(Arc::new(move || build(&context)))
}

/// `isGlobalActivities()`: a project can refuse the activities that have no
/// project. The question is only for one project.
fn includes_global(database: &RequestDatabase, projects: &[i64]) -> Result<bool, Thrown> {
    let &[project] = projects else {
        return Ok(true);
    };
    let sql = "SELECT global_activities FROM kimai2_projects WHERE id = ?";
    let rows = database.rows(sql, &php_array![project])?;
    let row = rows.first();
    Ok(row.is_none_or(|row| option(row, "global_activities").is_truthy()))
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
        choices::customers(context.database.manager()?, &context.viewer, &customers)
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
        choices::projects(manager, &context.viewer, &projects, &chosen_customers)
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
        let scope = if chosen_projects.is_empty() {
            ActivityScope::Global
        } else {
            ActivityScope::Projects {
                ids: &chosen_projects,
                includes_global: includes_global(&context.database, &chosen_projects)?,
            }
        };
        let manager = context.database.manager()?;
        choices::activities(manager, &context.viewer, &activities, scope)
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
        let columns = PhpArray::from_iter(ORDER_COLUMNS.map(|name| (name, Value::from(name))));
        let order = php_array![
            "asc" => Order::Ascending.keyword(),
            "desc" => Order::Descending.keyword(),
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
            ("size", PAGE_SIZE_TYPE, PhpArray::new()),
            ("page", hidden_type::CLASS, php_array!["empty_data" => 1]),
            (
                "order",
                choice_type::CLASS,
                php_array!["label" => "order", "search" => false, "choices" => order],
            ),
            (
                "orderBy",
                choice_type::CLASS,
                php_array!["search" => false, "label" => "orderBy", "choices" => columns],
            ),
        ];
        for (name, class, options) in fields {
            builder.add(name.into(), Some(class), options)?;
        }

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| add_entities(&context, event));
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("csrf_protection", Value::Bool(false).into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the form for a new query.
pub fn data(query: &TimesheetQuery) -> PhpArray {
    php_array![
        "searchTerm" => Value::Null,
        "daterange" => Value::new_object(DateRange::default()),
        "customers" => PhpArray::new(),
        "projects" => PhpArray::new(),
        "activities" => PhpArray::new(),
        "tags" => PhpArray::new(),
        "state" => STATE_ALL,
        "billable" => Value::Null,
        "exported" => STATE_ALL,
        "size" => query.page_size,
        "page" => query.page,
        "order" => query.order.keyword(),
        "orderBy" => query.order_by.as_str(),
    ]
}

/// The ids that are selected in a field.
fn selected_ids(field: &FormRef) -> Result<Vec<i64>, Error> {
    Ok(match field.get_view_data()? {
        Value::Array(ids) => ids.values().map(to_int).collect(),
        _ => Vec::new(),
    })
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
        let is_valid = field.is_synchronized() && field.get_errors(true, true)?.count() == 0;
        if !is_valid {
            continue;
        }
        match name.as_str() {
            "customers" => query.customers = selected_ids(&field)?,
            "projects" => query.projects = selected_ids(&field)?,
            "activities" => query.activities = selected_ids(&field)?,
            "tags" => query.tags = selected_ids(&field)?,
            _ => values.insert(name.as_str(), field.get_data()?),
        }
    }

    let number = |name: &str| to_int(&option(&values, name));
    let search = text_option(&values, "searchTerm");
    query.search_term = (!search.is_empty()).then(|| SearchTerm::new(&search));
    let range = DateRange::of(&option(&values, "daterange")).unwrap_or_default();
    query.begin = range.begin.as_ref().map(DateTimeImmutable::from);
    query.end = range.end.as_ref().map(DateTimeImmutable::from);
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
    let (size, page) = (number("size"), number("page"));
    if size > 0 {
        query.page_size = size;
    }
    if page > 0 {
        query.page = page;
    }
    let column = text_option(&values, "orderBy");
    if !column.is_empty() {
        query.order_by = column;
    }
    match text_option(&values, "order").as_str() {
        "ASC" => query.order = Order::Ascending,
        "DESC" => query.order = Order::Descending,
        _ => {}
    }
    Ok(())
}
