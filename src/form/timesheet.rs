//! `src/Form/TimesheetEditForm.php`, `TimesheetPreCreateForm.php` and
//! `API/TimesheetApiEditForm.php`: the forms for one time record.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::validator::ConstraintObject;

use super::entity::TEAM_TYPE;
use super::fields::{
    BILLABLE_TYPE, DATE_PICKER_TYPE, DATE_TIME_API_TYPE, DESCRIPTION_TYPE, DURATION_TYPE,
    FIXED_RATE_TYPE, HOURLY_RATE_TYPE, META_FIELDS_TYPE, TAGS_INPUT_TYPE, TIME_PICKER_TYPE,
    TIMESHEET_BILLABLE_TYPE, YES_NO_TYPE,
};
use super::select::{ACTIVITY_TYPE, CUSTOMER_TYPE, PROJECT_TYPE, TAGS_TYPE};
use super::user::USER_TYPE;
use super::{FormContext, define, is_on, option, query, set_defaults, text_option};
use crate::date_time_factory::modify;
use crate::doctrine::entity::{id_of, read, related};
use crate::doctrine::mapping::TIMESHEET;
use crate::repository::choices;
use crate::timesheet::calculators::calculate_billable;
use crate::timesheet::record::{BillableMode, Timesheet};

/// `TimesheetEditForm::class`.
pub const TIMESHEET_EDIT_FORM: &str = "App\\Form\\TimesheetEditForm";
/// `TimesheetPreCreateForm::class`.
pub const TIMESHEET_PRE_CREATE_FORM: &str = "App\\Form\\TimesheetPreCreateForm";

/// `TimesheetApiEditForm::class`.
pub const TIMESHEET_API_EDIT_FORM: &str = "App\\Form\\API\\TimesheetApiEditForm";

/// `TimesheetAdminEditForm::class`.
pub const TIMESHEET_ADMIN_EDIT_FORM: &str = "App\\Form\\TimesheetAdminEditForm";
/// `TimesheetMultiUserEditForm::class`.
pub const TIMESHEET_MULTI_USER_EDIT_FORM: &str = "App\\Form\\TimesheetMultiUserEditForm";

/// The hours in the menu of the duration when no setting limits a record.
const PRESET_HOURS: i64 = 10;

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    let clients = [
        Client::Browser,
        Client::Team,
        Client::ManyUsers,
        Client::Api,
    ];
    let forms = clients.map(|client| -> FormTypeRef {
        Arc::new(TimesheetEditForm {
            context: Arc::clone(context),
            client,
        })
    });
    let first: FormTypeRef = Arc::new(TimesheetPreCreateForm(Arc::clone(context)));
    forms.into_iter().chain([first]).collect()
}

/// The record of a form event.
fn record_of(event: &FormEvent) -> Result<Timesheet, Thrown> {
    let error = || Thrown::new("LogicException", "The form has no time record.", 0);
    Timesheet::of(event.get_data()).ok_or_else(error)
}

/// The id of an entity as a list.
pub(super) fn ids(entity: Option<&Object>) -> Result<Vec<i64>, Thrown> {
    Ok(entity.map_or(Ok(None), id_of)?.into_iter().collect())
}

/// The id that the user selected in a field.
pub(super) fn submitted_id(event: &FormEvent, name: &str) -> Option<i64> {
    let Value::Array(data) = event.get_data() else {
        return None;
    };
    match option(data, name) {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        id => Some(to_int(&id)),
    }
}

/// What a record had when the form was made.
#[derive(Clone, Default)]
pub struct Selection {
    pub is_new: bool,
    pub customer: Option<Object>,
    pub project: Option<Object>,
    pub activity: Option<Object>,
}

impl Selection {
    /// The selection of a record. An activity can give the project.
    fn of(record: &Timesheet) -> Result<Self, Thrown> {
        let (project, activity) = (record.project()?, record.activity()?);
        let project = match (project, &activity) {
            (None, Some(activity)) => related(activity, "project")?,
            (project, _) => project,
        };
        Ok(Self {
            is_new: record.id()?.is_none(),
            customer: record.customer()?,
            project,
            activity,
        })
    }

    /// The project that the user can keep for the selected customers. A new
    /// record cannot start with a hidden project.
    fn project_to_keep(&self, customers: &mut Vec<i64>) -> Result<Option<&Object>, Thrown> {
        let Some(project) = self.project.as_ref().filter(|_| self.is_new) else {
            return Ok(self.project.as_ref());
        };
        let customer = related(project, "customer")?;
        let customer = customer.map_or(Ok(Value::Null), |customer| read(&customer, "visible"))?;
        if !customer.is_truthy() {
            customers.clear();
            return Ok(None);
        }
        let is_visible = read(project, "visible")?.is_truthy();
        Ok(is_visible.then_some(project))
    }
}

/// The projects that began and did not end yet.
pub fn current_projects(
    context: &Arc<FormContext>,
    selected: Vec<i64>,
    customers: Vec<i64>,
) -> Value {
    projects_of_day(context, DateTimeImmutable::now(), selected, customers)
}

/// The projects that began and did not end yet on a day.
pub(super) fn projects_of_day(
    context: &Arc<FormContext>,
    day: DateTimeImmutable,
    selected: Vec<i64>,
    customers: Vec<i64>,
) -> Value {
    query(context, move |context| {
        let manager = context.database.manager()?;
        choices::projects(
            manager,
            &context.viewer,
            &selected,
            &customers,
            Some(&day),
            None,
        )
    })
}

/// `FormTrait`: the fields for the project and the activity of new work,
/// without a field for the customer. `more` has options for both fields.
///
/// # Errors
///
/// What a type or the database reports.
pub fn add_new_work(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    project: Option<Object>,
    more: &PhpArray,
) -> Result<(), Error> {
    let selection = Selection {
        is_new: true,
        ..Selection::default()
    };
    add_project(context, builder, &selection, more)?;
    let selection = Selection {
        project,
        ..selection
    };
    add_activity(context, builder, &selection, more)
}

/// The option of a field that the user must fill in, or not.
fn required(is_required: bool) -> PhpArray {
    php_array!["required" => is_required]
}

/// `array_merge($options, $more)`.
fn merged(mut options: PhpArray, more: &PhpArray) -> PhpArray {
    for (name, value) in more.iter() {
        options.insert(name.clone(), value.clone());
    }
    options
}

/// The field for the customer, which limits the projects. With one customer,
/// the user has nothing to select, so there is no field without `is_always`.
/// `enabled` is the option `project_enabled`.
///
/// # Errors
///
/// What a type or the database reports.
pub fn add_customer(
    context: &FormContext,
    builder: &dyn FormBuilderInterface,
    customer: Option<&Object>,
    is_always: bool,
    enabled: Value,
) -> Result<(), Error> {
    let manager = context.database.manager()?;
    let customers = choices::customers(manager, &context.viewer, &[], None)?;
    let customers = run_now(customers.get_query()?.get_result(HYDRATE_OBJECT))?;
    let count = match &customers {
        Value::Array(customers) => customers.len(),
        _ => 0,
    };
    if count < 2 && !is_always {
        return Ok(());
    }
    let options = php_array![
        "choices" => customers,
        "data" => customer.cloned().map_or(Value::Null, Value::Object),
        "required" => false,
        "placeholder" => "",
        "mapped" => false,
        "project_enabled" => enabled,
    ];
    builder.add("customer".into(), Some(CUSTOMER_TYPE), options)?;
    Ok(())
}

/// `FormTrait::addProject()`. `more` has other options for the field.
///
/// # Errors
///
/// What a type or the database reports.
pub fn add_project(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    selection: &Selection,
    more: &PhpArray,
) -> Result<(), Error> {
    let options = php_array![
        "placeholder" => "",
        "activity_enabled" => "project",
    ];
    let options = merged(options, more);
    let mut first = options.clone();
    let (selected, customers) = (
        ids(selection.project.as_ref())?,
        ids(selection.customer.as_ref())?,
    );
    let projects = current_projects(context, selected, customers);
    first.insert("query_builder", projects);
    builder.add("project".into(), Some(PROJECT_TYPE), first)?;

    // The user can select another customer, which has other projects.
    let (context, selection) = (Arc::clone(context), selection.clone());
    let listener = form_event::listener(move |event| {
        let mut customers = Vec::from_iter(submitted_id(event, "customer"));
        let selected = ids(selection.project_to_keep(&mut customers)?)?;
        let mut options = options.clone();
        options.insert("group_by", Value::Null);
        let projects = current_projects(&context, selected, customers);
        options.insert("query_builder", projects);
        let form = event.get_form();
        form.add("project".into(), Some(PROJECT_TYPE), &options)
    });
    builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
}

/// `FormTrait::addActivity()`. `more` has other options for the field.
///
/// # Errors
///
/// What a type or the database reports.
pub fn add_activity(
    context: &Arc<FormContext>,
    builder: &dyn FormBuilderInterface,
    selection: &Selection,
    more: &PhpArray,
) -> Result<(), Error> {
    let more = more.clone();
    let (context, selected) = (Arc::clone(context), ids(selection.activity.as_ref())?);
    let options = move |projects: Vec<i64>| {
        let selected = selected.clone();
        let activities = query(&context, move |context| {
            choices::activities_of(&context.database, &context.viewer, &selected, &projects)
        });
        let options = php_array![
            "placeholder" => "",
            "allow_create" => false,
            "query_builder" => activities,
        ];
        merged(options, &more)
    };
    let first = options(ids(selection.project.as_ref())?);
    builder.add("activity".into(), Some(ACTIVITY_TYPE), first)?;

    // The user can select another project, which has other activities.
    let listener = form_event::listener(move |event| {
        let Some(project) = submitted_id(event, "project") else {
            return Ok(());
        };
        let form = event.get_form();
        form.add(
            "activity".into(),
            Some(ACTIVITY_TYPE),
            &options(vec![project]),
        )
    });
    builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
}

/// `TimesheetPreCreateForm`: the values of a new record that a link can have.
struct TimesheetPreCreateForm(Arc<FormContext>);

impl FormTypeInterface for TimesheetPreCreateForm {
    fn class(&self) -> &'static str {
        TIMESHEET_PRE_CREATE_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let selection = Selection {
            is_new: true,
            ..Selection::default()
        };
        add_project(&self.0, builder, &selection, &required(false))?;
        add_activity(&self.0, builder, &selection, &required(false))?;
        let optional = php_array!["required" => false];
        builder.add(
            "description".into(),
            Some(DESCRIPTION_TYPE),
            optional.clone(),
        )?;
        builder.add("tags".into(), Some(TAGS_INPUT_TYPE), optional.clone())?;
        builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
        if is_on(options, "include_user") {
            builder.add("user".into(), Some(USER_TYPE), optional)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "include_user", &["bool"], false)?;
        // This group has no rules: the record is not complete yet.
        let groups = PhpArray::list([Value::from("none")]);
        set_defaults(
            resolver,
            [
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
                ("validation_groups", groups.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The date of a field.
fn field_date(event: &FormEvent, name: &str) -> Result<Option<DateTimeImmutable>, Error> {
    Ok(date_of(&event.get_form().get(name)?.get_data()?))
}

/// The seconds that a changed time gets. The form has none, so a stored time
/// keeps its own ones when its hour and minute are the same.
fn seconds_to_keep(
    record: &Timesheet,
    old: Option<&DateTimeImmutable>,
    time: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let is_same = old.is_some_and(|old| old.format("H:i") == time.format("H:i"));
    if !is_same || record.id()?.is_none() {
        return Ok(0);
    }
    Ok(old.map_or(0, |old| part(old, "s")))
}

/// A part of a date as a number.
fn part(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

/// `$date->setTime($time->format('H'), $time->format('i'), $seconds)`.
fn with_time(
    date: &DateTimeImmutable,
    time: &DateTimeImmutable,
    seconds: i64,
) -> Result<DateTimeImmutable, Thrown> {
    date.set_time(part(time, "H"), part(time, "i"), seconds, 0)
        .map_err(|error| thrown(&error))
}

fn is_same_time(old: Option<&DateTimeImmutable>, new: &DateTimeImmutable) -> bool {
    old.is_some_and(|old| old.get_timestamp() == new.get_timestamp())
}

/// `addBegin()`: a field for the day and one for the time.
fn add_begin(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    for (name, class, label) in [
        ("begin_date", DATE_PICKER_TYPE, "date"),
        ("begin_time", TIME_PICKER_TYPE, "starttime"),
    ] {
        let not_blank = NotBlank::new(NotBlankOptions::default());
        let mut options = options.clone();
        options.insert("label", label.into());
        options.insert("mapped", false.into());
        let constraints = ConstraintObject::list(&[Arc::new(not_blank)]);
        options.insert("constraints", constraints);
        builder.add(name.into(), Some(class), options)?;
    }

    let show = form_event::listener(|event| {
        let Some(begin) = record_of(event)?.begin()? else {
            return Ok(());
        };
        for name in ["begin_date", "begin_time"] {
            let field = event.get_form().get(name)?;
            field.set_data(DateTime::object(begin.clone()))?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;

    let apply = form_event::listener(|event| {
        let record = record_of(event)?;
        let (day, time) = (
            field_date(event, "begin_date")?,
            field_date(event, "begin_time")?,
        );
        let (Some(day), Some(time)) = (day, time) else {
            return Ok(());
        };
        let old = record.begin()?;
        let seconds = seconds_to_keep(&record, old.as_ref(), &time)?;
        let begin = with_time(&day, &time, seconds)?;
        if !is_same_time(old.as_ref(), &begin) {
            record.set_begin(&begin)?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::SUBMIT, apply, 0)
}

/// `addEnd()`: a field for the time. The end is less than a day after the
/// begin.
fn add_end(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    let mut options = options.clone();
    options.insert("required", false.into());
    options.insert("label", "endtime".into());
    options.insert("mapped", false.into());
    builder.add("end_time".into(), Some(TIME_PICKER_TYPE), options)?;

    let show = form_event::listener(|event| match record_of(event)?.end()? {
        Some(end) => {
            let field = event.get_form().get("end_time")?;
            field.set_data(DateTime::object(end))
        }
        None => Ok(()),
    });
    builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;

    let apply = form_event::listener(|event| {
        let record = record_of(event)?;
        let old = record.end()?;
        let Some(time) = field_date(event, "end_time")? else {
            return Ok(record.set_end(None)?);
        };
        let begin = record.begin()?.ok_or_else(|| {
            let message = "Cannot work with timesheets without start time";
            Thrown::new("Exception", message, 0)
        })?;
        let seconds = seconds_to_keep(&record, old.as_ref(), &time)?;
        let mut end = with_time(&begin, &time, seconds)?;
        if end < begin {
            end = modify(&end, "+ 1 day")?;
        }
        if !is_same_time(old.as_ref(), &end) {
            record.set_end(Some(&end))?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::SUBMIT, apply, 0)
}

/// `addDuration()`. The duration always gives the end when the user cannot
/// change the times.
fn add_duration(
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
    has_focus: bool,
) -> Result<(), Error> {
    let sets_end = !is_on(options, "allow_begin_datetime") || !is_on(options, "allow_end_datetime");
    let mut attributes = php_array!["placeholder" => "0:00"];
    if has_focus {
        attributes.insert("autofocus", "autofocus".into());
    }
    let mut field = php_array![
        "required" => false,
        "attr" => attributes,
        "parse_mode" => "integer_minutes",
    ];
    for (name, preset) in [
        ("duration_minutes", "preset_minutes"),
        ("duration_hours", "preset_hours"),
    ] {
        let value = option(options, name);
        if to_int(&value) > 0 {
            field.insert(preset, value);
        }
    }
    builder.add("duration".into(), Some(DURATION_TYPE), field)?;

    let show = form_event::listener(|event| {
        if record_of(event)?.is_running()? {
            event.get_form().get("duration")?.set_data(Value::Null)?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;

    let apply = form_event::listener(move |event| {
        let record = record_of(event)?;
        let is_running = record.is_running()?;
        if let Value::Int(duration) = event.get_form().get("duration")?.get_data()?
            && duration > 0
            && is_running
        {
            record.set_duration(Some(duration))?;
        }
        let duration = record.duration()?.unwrap_or(0);
        if duration > 0 && (sets_end || is_running) {
            let error = || Thrown::new("Error", "The record has no begin.", 0);
            let begin = record.begin()?.ok_or_else(error)?;
            let end = modify(&begin, &format!("+ {duration} seconds"))?;
            record.set_end(Some(&end))?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::SUBMIT, apply, 0)
}

/// The transformer of `addBillable()`: the field shows what is stored, and
/// the selected mode gives the new value.
fn billable_transformer() -> CallbackTransformer {
    let record = |value: &Value| {
        let error = || Thrown::new("TypeError", "The data is no time record.", 0);
        Timesheet::of(value).ok_or_else(error)
    };
    CallbackTransformer::new(
        move |value| {
            let record = record(value)?;
            if record.billable_mode()? == Some(BillableMode::Default) {
                record.set_billable_mode(if record.is_billable()? {
                    BillableMode::Yes
                } else {
                    BillableMode::No
                })?;
            }
            Ok(value.clone())
        },
        move |value| {
            calculate_billable(&record(value)?)?;
            Ok(value.clone())
        },
    )
}

/// `addBillable()` of the API: a client only sends if the record is billable.
fn add_billable_flag(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    builder.add("billable".into(), Some(BILLABLE_TYPE), PhpArray::new())?;
    let set_mode = form_event::listener(|event| {
        let Value::Array(mut data) = event.get_data().clone() else {
            return Ok(());
        };
        let Some(is_billable) = data.get(&"billable".into()).map(Value::is_truthy) else {
            return Ok(());
        };
        let mode = if is_billable {
            BillableMode::Yes
        } else {
            BillableMode::No
        };
        event.get_form().add(
            "billableMode".into(),
            Some(TIMESHEET_BILLABLE_TYPE),
            &PhpArray::new(),
        )?;
        data.insert("billableMode", mode.name().into());
        event.set_data(Value::Array(data))
    });
    builder.add_event_listener(form_events::PRE_SUBMIT, set_mode, 0)
}

/// Who fills in the form.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Client {
    /// The user, for the own records.
    Browser,
    /// The user, for the records of all users (`TimesheetAdminEditForm`).
    Team,
    /// The same for a new record of many users (`TimesheetMultiUserEditForm`).
    ManyUsers,
    Api,
}

impl Client {
    /// `TimesheetAdminEditForm` and its subclass.
    const fn is_team(self) -> bool {
        matches!(self, Self::Team | Self::ManyUsers)
    }

    /// The class of the form.
    const fn class(self) -> &'static str {
        match self {
            Self::Browser => TIMESHEET_EDIT_FORM,
            Self::Team => TIMESHEET_ADMIN_EDIT_FORM,
            Self::ManyUsers => TIMESHEET_MULTI_USER_EDIT_FORM,
            Self::Api => TIMESHEET_API_EDIT_FORM,
        }
    }

    /// The options of a team form: it always has all times.
    fn options(self, options: &PhpArray) -> PhpArray {
        let mut options = options.clone();
        if self.is_team() {
            for name in [
                "allow_begin_datetime",
                "allow_end_datetime",
                "allow_duration",
            ] {
                options.insert(name, true.into());
            }
        }
        if self == Self::ManyUsers {
            options.insert("include_user", false.into());
        }
        options
    }
}

/// `TimesheetEditForm` and its subclasses. The form of the API has some other
/// fields, but the same rules, and the extension for the forms of the API
/// changes it too.
struct TimesheetEditForm {
    context: Arc<FormContext>,
    client: Client,
}

impl TimesheetEditForm {
    /// The fields for the times.
    fn add_times(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
        timezone: &str,
        is_new: bool,
    ) -> Result<(), Error> {
        let mut zone = php_array!["model_timezone" => timezone, "view_timezone" => timezone];
        let format = option(options, "date_format");
        if !format.is_null() {
            zone.insert("format", format);
        }
        let (has_begin, has_end) = (
            is_on(options, "allow_begin_datetime"),
            is_on(options, "allow_end_datetime"),
        );
        for (name, is_allowed) in [("begin", has_begin), ("end", has_end)] {
            match self.client {
                _ if !is_allowed => {}
                Client::Api => {
                    let mut field = zone.clone();
                    field.insert("label", name.into());
                    field.insert("required", false.into());
                    builder.add(name.into(), Some(DATE_TIME_API_TYPE), field)?;
                }
                _ if name == "begin" => add_begin(builder, &zone)?,
                _ => add_end(builder, &zone)?,
            }
        }
        if is_on(options, "allow_duration") {
            add_duration(builder, options, is_new)?;
        }
        if self.context.configuration.is_break_time_enabled() {
            let pause = php_array!["label" => "break", "required" => false, "icon" => "break"];
            builder.add("break".into(), Some(DURATION_TYPE), pause)?;
        }
        Ok(())
    }

    /// The fields that select who gets the record. They are no part of it, so
    /// the page reads them from the form.
    fn add_people(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
        let teams = php_array!["multiple" => true, "required" => false, "mapped" => false];
        let mut users = teams.clone();
        users.insert("label", "users".into());
        builder.add("users".into(), Some(USER_TYPE), users)?;
        builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
        Ok(())
    }

    /// `buildForm()`.
    fn build(&self, builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
        let (client, options) = (self.client, &self.client.options(options));
        let record = Timesheet::of(&option(options, "data"));
        let selection = record.as_ref().map(Selection::of).transpose()?;
        let selection = selection.unwrap_or(Selection {
            is_new: true,
            ..Selection::default()
        });
        let user = record.as_ref().map(Timesheet::user).transpose()?.flatten();
        let begin = record.map_or(Ok(None), |record| record.begin())?;
        let timezone = begin.map_or_else(
            || text_option(options, "timezone"),
            |begin| begin.get_timezone().get_name(),
        );
        let currency = selection.customer.as_ref();
        let currency = currency.map(|customer| read(customer, "currency"));
        let currency = currency.transpose()?.unwrap_or(Value::Bool(false));

        self.add_times(builder, options, &timezone, selection.is_new)?;
        if is_on(options, "customer") {
            let is_always = !selection.is_new || client.is_team();
            let customer = selection.customer.as_ref();
            add_customer(
                &self.context,
                builder,
                customer,
                is_always,
                "customer".into(),
            )?;
        }
        add_project(&self.context, builder, &selection, &required(true))?;
        add_activity(&self.context, builder, &selection, &required(true))?;

        let mut description = php_array!["required" => false];
        if !selection.is_new {
            description.insert("attr", php_array!["autofocus" => "autofocus"].into());
        }
        builder.add("description".into(), Some(DESCRIPTION_TYPE), description)?;
        let tags = php_array!["required" => false];
        if client != Client::Api {
            builder.add("tags".into(), Some(TAGS_TYPE), tags.clone())?;
        }
        if is_on(options, "include_rate") {
            let rate = php_array!["currency" => currency];
            builder.add("fixedRate".into(), Some(FIXED_RATE_TYPE), rate.clone())?;
            builder.add("hourlyRate".into(), Some(HOURLY_RATE_TYPE), rate)?;
        }
        if is_on(options, "include_user") {
            let users = php_array!["include_users" => PhpArray::list(user.map(Value::Object))];
            builder.add("user".into(), Some(USER_TYPE), users)?;
            if client == Client::Api {
                builder.get("user")?.set_required(false)?;
            }
        }
        if client != Client::Api {
            builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
        }
        if is_on(options, "include_exported") {
            let exported = php_array!["label" => "exported"];
            builder.add("exported".into(), Some(YES_NO_TYPE), exported)?;
        }
        if is_on(options, "include_billable") {
            if client == Client::Api {
                add_billable_flag(builder)?;
            } else {
                let class = Some(TIMESHEET_BILLABLE_TYPE);
                builder.add("billableMode".into(), class, PhpArray::new())?;
            }
        }
        if client == Client::Api {
            // A client sends the names in one text.
            builder.add("tags".into(), Some(TAGS_INPUT_TYPE), tags)?;
        }
        builder.add_model_transformer(Arc::new(billable_transformer()), false)?;
        if client == Client::ManyUsers {
            Self::add_people(builder)?;
        }
        Ok(())
    }
}

impl FormTypeInterface for TimesheetEditForm {
    fn class(&self) -> &'static str {
        self.client.class()
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        self.build(builder, options)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let setting = "timesheet.rules.long_running_duration";
        let longest = to_int(&self.context.configuration.find(setting));
        let hours = if longest > 0 {
            longest / 60
        } else {
            PRESET_HOURS
        };
        let attributes = php_array![
            "data-form-event" => "kimai.timesheetUpdate",
            "data-msg-success" => "action.update.success",
            "data-msg-error" => "action.update.error",
        ];
        for (name, default) in [
            ("include_user", self.client == Client::Api),
            ("include_exported", self.client == Client::Api),
            ("include_billable", true),
            ("include_rate", true),
            ("customer", false),
            ("allow_begin_datetime", true),
            ("allow_end_datetime", true),
            ("allow_duration", false),
        ] {
            define(resolver, name, &["bool"], default)?;
        }
        define(resolver, "duration_minutes", &["int", "null"], Value::Null)?;
        define(resolver, "duration_hours", &["int"], hours)?;
        define(resolver, "date_format", &["string", "null"], Value::Null)?;
        let timezone = self.context.timezone.as_str();
        define(resolver, "timezone", &["string"], timezone)?;
        set_defaults(
            resolver,
            [
                ("data_class", TIMESHEET.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "timesheet_edit".into()),
                ("docu_chapter", "timesheet.html".into()),
                ("method", "POST".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
