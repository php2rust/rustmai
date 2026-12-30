//! `src/Form/Toolbar/TimesheetToolbarForm.php`: the search form of the lists
//! with timesheet records.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{
    CustomerChoice, ProjectDates, add_customers, add_page_and_order, add_projects, apply_base,
    base_data, is_valid, selected_ids, set_toolbar_defaults, submitted_ids,
};
use crate::doctrine::entity::{id, id_of};
use crate::form::date_range::{DATE_RANGE_TYPE, DateRange};
use crate::form::entity::TEAM_TYPE;
use crate::form::search::{BILLABLE_SEARCH_TYPE, SEARCH_TERM_TYPE};
use crate::form::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE, TAGS_TYPE};
use crate::form::user::USER_TYPE;
use crate::form::{FormContext, define, is_on, option, query};
use crate::repository::query::{State, Team, TimesheetQuery};
use crate::repository::{choices, team, user};
use crate::team::users as members;
use crate::timesheet::record::elements;

/// `TimesheetToolbarForm::class`.
pub const TIMESHEET_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\TimesheetToolbarForm";

/// The option for the fields with the users and the teams.
pub const INCLUDE_USER: &str = "include_user";
/// The option for a list that can have the order of the users
/// (`addAllowedOrderColumns('user')`).
pub const ORDER_BY_USER: &str = "order_by_user";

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

/// Replaces the three empty select boxes by those for the submitted data.
/// Each one depends on the selection in the others.
fn add_entities(context: &Arc<FormContext>, event: &FormEvent) -> Result<(), Error> {
    add_customers(
        context,
        event,
        CustomerChoice {
            projects: "projects",
            dates: ProjectDates::Any,
            keeps_selected: true,
        },
    )?;
    add_projects(context, event, "activities")?;

    let projects = submitted_ids(event.get_data(), "projects");
    let activities = submitted_ids(event.get_data(), "activities");
    let builder = query(context, move |context| {
        let database = &context.database;
        choices::activities_of(database, &context.viewer, &activities, &projects)
    });
    let options = php_array![
        "multiple" => true,
        "required" => false,
        "query_builder" => builder,
    ];
    event
        .get_form()
        .add("activities".into(), Some(ACTIVITY_TYPE), &options)
}

/// `TimesheetToolbarForm`.
pub struct TimesheetToolbarForm(Arc<FormContext>);

impl TimesheetToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }

    /// The fields for the users and for the teams, if there are some to
    /// select (`ToolbarHelper::cleanupForm()`).
    fn people(&self) -> Result<Vec<(&'static str, &'static str, PhpArray)>, Error> {
        let manager = self.0.database.manager()?;
        let many = |label| php_array!["label" => label, "multiple" => true, "required" => false];
        let mut fields = Vec::new();
        if user::count_enabled(manager)? > 1 {
            fields.push(("users", USER_TYPE, many("user")));
        }
        if team::exist(manager)? {
            fields.push(("teams", TEAM_TYPE, many("team")));
        }
        Ok(fields)
    }
}

impl FormTypeInterface for TimesheetToolbarForm {
    fn class(&self) -> &'static str {
        TIMESHEET_TOOLBAR_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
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
        ];
        let last = [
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
        let add = |(name, class, options): (&str, _, _)| {
            builder.add(name.into(), Some(class), options).map(drop)
        };
        fields.into_iter().try_for_each(add)?;
        if is_on(options, INCLUDE_USER) {
            self.people()?.into_iter().try_for_each(add)?;
        }
        last.into_iter().try_for_each(add)?;
        let by_user = is_on(options, ORDER_BY_USER).then_some("user");
        let columns = ORDER_COLUMNS.into_iter().chain(by_user);
        add_page_and_order(builder, columns.map(|name| (name, name)))?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| add_entities(&context, event));
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, INCLUDE_USER, &["bool"], false)?;
        define(resolver, ORDER_BY_USER, &["bool"], false)?;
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
        ("users", PhpArray::new().into()),
        ("teams", PhpArray::new().into()),
        ("state", STATE_ALL.into()),
        ("billable", Value::Null),
        ("exported", STATE_ALL.into()),
    ] {
        data.insert(name, value);
    }
    StdClass::object(data)
}

/// The entities that are selected in a field.
pub fn selected(data: &Value) -> Result<Vec<Object>, Error> {
    Ok(match data {
        Value::Array(entities) => {
            let entities = entities.values().filter_map(Value::as_object);
            entities.cloned().collect()
        }
        Value::Object(_) => elements(data)?,
        _ => Vec::new(),
    })
}

/// The teams with the ids of their members.
fn selected_teams(teams: &Value) -> Result<Vec<Team>, Error> {
    let mut selection = Vec::new();
    for team in selected(teams)? {
        let users = members(&team)?;
        selection.push(Team {
            id: id(&team)?,
            is_led: false,
            members: ids(&users)?,
        });
    }
    Ok(selection)
}

/// The ids of stored entities.
fn ids(entities: &[Object]) -> Result<Vec<i64>, Error> {
    let mut ids = Vec::new();
    for entity in entities {
        ids.extend(id_of(entity)?);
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
        // Kimai does not reset these two: a user that the viewer cannot see
        // does not remove the others from the search.
        match name.as_str() {
            "users" if field.is_synchronized() => {
                query.users = ids(&selected(&field.get_data()?)?)?;
                continue;
            }
            "teams" if field.is_synchronized() => {
                query.teams = selected_teams(&field.get_data()?)?;
                continue;
            }
            _ if !is_valid(&field)? => continue,
            _ => {}
        }
        match name.as_str() {
            "customers" => query.customers = selected_ids(&field)?,
            "projects" => query.projects = selected_ids(&field)?,
            "activities" => query.activities = selected_ids(&field)?,
            "tags" => query.tags = ids(&selected(&field.get_data()?)?)?,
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
