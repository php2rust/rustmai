//! `Form/`: the forms for a planned activity and a reservation, the search
//! form, and the fields for the public holidays.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, read, read_text, related, write};
use kimai_rs::form::entity::COLOR_PICKER_TYPE;
use kimai_rs::form::fields::{DATE_PICKER_TYPE, YES_NO_TYPE};
use kimai_rs::form::select::CUSTOMER_TYPE;
use kimai_rs::form::timesheet::{Selection, add_project};
use kimai_rs::form::toolbar::timesheet::{people, selected};
use kimai_rs::form::toolbar::{apply_base, set_toolbar_defaults, valid_values};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, define, is_on, option, query, set_defaults, text_option};
use kimai_rs::repository::choices;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    choice_type, hidden_type, integer_type, number_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::{DefaultValue, OptionsResolver};
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::{GreaterThanOrEqual, LessThanOrEqual};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use crate::entity::{
    PLANNED_ACTIVITY, RESERVATION, is_on as has, is_project_work, set_reservation, set_time_off,
};
use crate::holidays::{
    NONE, SETTING_OBSERVANCES, calendar_name, calendars, observances, parse_observances,
};
use crate::query::{BY_FREE_HOURS, BY_NAME, PlannerQuery, Planning};
use crate::repository::reservations;

pub(crate) const ACTIVITY_FORM: &str = "KimaiPlugin\\PlannerBundle\\Form\\PlannedActivityEditForm";
pub(crate) const ACTIVITY_API_FORM: &str =
    "KimaiPlugin\\PlannerBundle\\Form\\PlannedActivityApiForm";
pub(crate) const RESERVATION_FORM: &str = "KimaiPlugin\\PlannerBundle\\Form\\ReservationForm";
pub(crate) const SEARCH_FORM: &str =
    "KimaiPlugin\\PlannerBundle\\Form\\Toolbar\\PlannerToolbarForm";
pub(crate) const CALENDAR_TYPE: &str =
    "KimaiPlugin\\PlannerBundle\\Form\\Type\\HolidayCalendarType";
pub(crate) const CALENDAR_PREFERENCE_TYPE: &str =
    "KimaiPlugin\\PlannerBundle\\Form\\Type\\HolidayCalendarPreferenceType";
pub(crate) const OBSERVANCES_TYPE: &str =
    "KimaiPlugin\\PlannerBundle\\Form\\Type\\HolidayObservancesType";

/// The form has a field for the user.
pub(crate) const INCLUDE_USER: &str = "include_user";
/// The form has a field for the number of copies in the next weeks.
pub(crate) const INCLUDE_RECURRENCE: &str = "include_recurrence";
/// The user selects if a change is also for the next activities of a series.
pub(crate) const INCLUDE_RECURRENCE_MODE: &str = "include_recurrence_mode";
/// The user can plan reserved time (`plan_reservations_planner`).
pub(crate) const INCLUDE_RESERVATION: &str = "include_reservation";
/// The option of [`CALENDAR_TYPE`] for the preference of a user.
const USER_OVERRIDE: &str = "user_override";

/// The form types of the plugin.
pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(ActivityForm(Arc::clone(context))),
        Arc::new(ActivityApiForm),
        Arc::new(ReservationForm),
        Arc::new(SearchForm(Arc::clone(context))),
        Arc::new(CalendarType(Arc::clone(context))),
        Arc::new(CalendarPreferenceType),
        Arc::new(ObservancesType(Arc::clone(context))),
    ]
}

/// A field with a name, a class and options.
type Field = (&'static str, &'static str, PhpArray);

fn add_all(
    builder: &dyn FormBuilderInterface,
    fields: impl IntoIterator<Item = Field>,
) -> Result<(), Error> {
    for (name, class, options) in fields {
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// The activity of a form event.
fn activity_of(event: &FormEvent) -> Option<Object> {
    event.get_data().as_object().cloned()
}

/// `PlannedActivityEditForm`.
struct ActivityForm(Arc<FormContext>);

impl ActivityForm {
    /// The fields for the customer and the project.
    fn add_work(&self, builder: &dyn FormBuilderInterface, activity: &Object) -> Result<(), Error> {
        let selection = Selection {
            is_new: read(activity, "id")?.is_null(),
            customer: related(activity, "customer")?,
            project: related(activity, "project")?,
            activity: None,
        };
        let customer = selection.customer.as_ref().map(id).transpose()?;
        let customer: Vec<i64> = customer.into_iter().collect();
        let customers = query(&self.0, move |context| {
            let manager = context.database.manager()?;
            choices::customers(manager, &context.viewer, &customer, None)
        });
        let customer = php_array![
            "label" => "customer",
            "required" => is_project_work(activity)?,
            "placeholder" => "",
            "query_builder" => customers,
            "project_enabled" => true,
            "attr" => php_array!["autofocus" => "autofocus"],
        ];
        builder.add("customer".into(), Some(CUSTOMER_TYPE), customer)?;
        let project = php_array![
            "label" => "project",
            "required" => false,
            "activity_enabled" => false,
        ];
        add_project(&self.0, builder, &selection, &project)
    }

    /// The reservations that the user can select, with that of the activity,
    /// also if it is in the archive.
    fn reservation(&self, activity: &Object) -> Result<Option<Field>, Error> {
        let mut choices = reservations(&self.0.database, false)?;
        if let Some(current) = related(activity, "reservation")? {
            let current_id = id(&current)?;
            if !choices
                .iter()
                .any(|one| id(one).is_ok_and(|id| id == current_id))
            {
                choices.push(current);
            }
        }
        if choices.is_empty() {
            return Ok(None);
        }
        let value = entity_text(|reservation| Ok(id(reservation)?.to_string()));
        let label = entity_text(|reservation| read_text(reservation, "name"));
        let options = php_array![
            "label" => "planner.reservation",
            "help" => "planner.reservation_help",
            "required" => false,
            "placeholder" => "",
            "choices" => PhpArray::list(choices.into_iter().map(Value::Object)),
            "choice_value" => value,
            "choice_label" => label,
            "choice_translation_domain" => false,
        ];
        Ok(Some(("reservation", choice_type::CLASS, options)))
    }
}

/// A callable that makes a text of an entity. Nothing is an empty text.
fn entity_text(text: fn(&Object) -> Result<String, Thrown>) -> Value {
    Callable::new(move |arguments| match arguments.first() {
        Some(Value::Object(entity)) => Ok(text(entity)?.into()),
        _ => Ok("".into()),
    })
    .to_value()
}

/// The fields after the customer, the project and the reservation: a change
/// of these removes the other ones while the form fills in the activity.
fn planning_fields(activity: &Object) -> Result<[Field; 6], Error> {
    let time_off = php_array![
        "label" => "planner.time_off",
        "help" => "planner.time_off_help",
        "required" => false,
    ];
    let day = |label: &str| php_array!["label" => label, "required" => true];
    let hours = php_array![
        "label" => "planner.hours_per_day",
        "required" => !has(activity, "timeOff")?,
        "html5" => true,
        "scale" => 2,
        "attr" => php_array!["step" => "0.25", "min" => "0.25", "max" => "24"],
    ];
    let color = php_array![
        "label" => "label.color",
        "required" => false,
        "empty_data" => Value::Null,
    ];
    let tentative = php_array![
        "label" => "planner.tentative",
        "help" => "planner.tentative_help",
    ];
    Ok([
        ("timeOff", YES_NO_TYPE, time_off),
        ("begin", DATE_PICKER_TYPE, day("label.begin")),
        ("end", DATE_PICKER_TYPE, day("label.end")),
        ("hoursPerDay", number_type::CLASS, hours),
        ("color", COLOR_PICKER_TYPE, color),
        ("tentative", YES_NO_TYPE, tentative),
    ])
}

/// The number of weeks in which the activity is repeated.
fn recurrence() -> Result<Field, Error> {
    let limit = |limit: i64| ComparisonOptions {
        value: Value::Int(limit),
        ..ComparisonOptions::default()
    };
    let refused = |error: ValidatorError| Error::php(error.to_thrown());
    let least = GreaterThanOrEqual::new(limit(0)).map_err(refused)?;
    let most = LessThanOrEqual::new(limit(104)).map_err(refused)?;
    let rules: [Arc<dyn Constraint>; 2] = [Arc::new(least), Arc::new(most)];
    let rules = ConstraintObject::list(&rules);
    let attributes = php_array![
        "min" => "0",
        "max" => "52",
        "step" => "1",
        "placeholder" => "0",
    ];
    let options = php_array![
        "label" => "planner.recurrent_weeks",
        "required" => false,
        "mapped" => false,
        "attr" => attributes,
        "constraints" => rules,
    ];
    Ok(("recurrentWeeks", integer_type::CLASS, options))
}

/// One activity or also the next ones of the series.
pub(crate) fn series_choice(label: Value, [single, future]: [&str; 2]) -> PhpArray {
    php_array![
        "label" => label,
        "expanded" => true,
        "multiple" => false,
        "choices" => php_array![single => "single", future => "future"],
        "data" => "single",
    ]
}

/// Time off without hours is the whole day.
fn empty_hours(event: &mut FormEvent) -> Result<(), Error> {
    let Value::Array(mut data) = event.get_data().clone() else {
        return Ok(());
    };
    let Some(time_off) = data.get(&"timeOff".into()).cloned() else {
        return Ok(());
    };
    if data.contains_key(&"hoursPerDay".into()) {
        return Ok(());
    }
    let is_off = match &time_off {
        Value::String(text) => text.is_empty() || *text == "0" || *text == "false",
        Value::Null | Value::Bool(false) | Value::Int(0) => true,
        _ => false,
    };
    let activity = event.get_form().get_data()?;
    let was_time_off = activity
        .as_object()
        .map_or(Ok(false), |activity| has(activity, "timeOff"))?;
    if !is_off && !was_time_off {
        data.insert("hoursPerDay", "".into());
        event.set_data(Value::Array(data))?;
    }
    Ok(())
}

/// `fillCustomerFromProject($event)`: a project without a customer brings its
/// own.
fn fill_customer(event: &FormEvent) -> Result<(), Error> {
    let Some(activity) = activity_of(event) else {
        return Ok(());
    };
    if related(&activity, "customer")?.is_none()
        && let Some(project) = related(&activity, "project")?
        && let Some(customer) = related(&project, "customer")?
    {
        write(&activity, "customer", Value::Object(customer))?;
    }
    Ok(())
}

/// Removes the customer and the project that the user sent for time off or
/// for reserved time.
fn drop_work(event: &FormEvent) -> Result<(), Error> {
    let Some(activity) = activity_of(event) else {
        return Ok(());
    };
    if has(&activity, "timeOff")? {
        set_time_off(&activity, true)?;
    }
    if let Some(reservation) = related(&activity, "reservation")? {
        set_reservation(&activity, Some(&reservation))?;
    }
    Ok(())
}

impl FormTypeInterface for ActivityForm {
    fn class(&self) -> &'static str {
        ACTIVITY_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let data = option(options, "data");
        let activity = data
            .as_object()
            .ok_or_else(|| Thrown::new("LogicException", "The form has no planned activity.", 0))?;
        if is_on(options, INCLUDE_USER) {
            let user = php_array![
                "label" => "label.user",
                "required" => option(options, "user_required"),
                "width" => false,
            ];
            builder.add("user".into(), Some(USER_TYPE), user)?;
        }
        self.add_work(builder, activity)?;
        if is_on(options, INCLUDE_RESERVATION) {
            add_all(builder, self.reservation(activity)?)?;
        }
        let mut fields = planning_fields(activity)?;
        let format = option(options, "date_format");
        if !format.is_null() {
            for (_, _, options) in &mut fields[1..3] {
                options.remove(&"label".into());
                options.insert("format", format.clone());
            }
        }
        add_all(builder, fields)?;
        if is_on(options, INCLUDE_RECURRENCE) {
            add_all(builder, [recurrence()?])?;
        }
        if is_on(options, INCLUDE_RECURRENCE_MODE) {
            let texts = ["planner.edit_single", "planner.edit_future"];
            let mut mode = series_choice("planner.edit_recurring_prompt".into(), texts);
            mode.insert("mapped", false.into());
            add_all(builder, [("edit_mode", choice_type::CLASS, mode)])?;
        }
        let comment = php_array![
            "label" => "label.comment",
            "required" => false,
            "attr" => php_array!["rows" => 3],
        ];
        add_all(builder, [("comment", textarea_type::CLASS, comment)])?;
        for (event, listener, priority) in [
            (
                form_events::PRE_SUBMIT,
                form_event::listener(empty_hours),
                0,
            ),
            // Before the validation, which has the priority 0.
            (
                form_events::POST_SUBMIT,
                form_event::listener(|event| drop_work(event)),
                10,
            ),
            (
                form_events::SUBMIT,
                form_event::listener(|event| fill_customer(event)),
                0,
            ),
        ] {
            builder.add_event_listener(event, listener, priority)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for name in [
            INCLUDE_USER,
            INCLUDE_RECURRENCE,
            INCLUDE_RECURRENCE_MODE,
            INCLUDE_RESERVATION,
        ] {
            define(resolver, name, &["bool"], false)?;
        }
        define(resolver, "user_required", &["bool"], true)?;
        define(resolver, "date_format", &["string", "null"], Value::Null)?;
        let attributes = php_array!["data-form-event" => "kimai.plannerActivityUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", PLANNED_ACTIVITY.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "token".into()),
                ("csrf_token_id", "planner_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PlannedActivityApiForm`.
struct ActivityApiForm;

impl FormTypeInterface for ActivityApiForm {
    fn class(&self) -> &'static str {
        ACTIVITY_API_FORM
    }

    fn get_parent(&self) -> Option<String> {
        Some(ACTIVITY_FORM.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("user_required", false.into()),
                ("date_format", "yyyy-MM-dd".into()),
                ("csrf_protection", false.into()),
                ("attr", PhpArray::new().into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ReservationForm`.
struct ReservationForm;

impl FormTypeInterface for ReservationForm {
    fn class(&self) -> &'static str {
        RESERVATION_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let name = php_array![
            "label" => "name",
            "help" => "planner.reservation.name_help",
            "attr" => php_array!["autofocus" => "autofocus", "maxlength" => 100],
        ];
        let color = php_array!["label" => "color", "required" => false];
        add_all(
            builder,
            [
                ("name", text_type::CLASS, name),
                ("color", COLOR_PICKER_TYPE, color),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.plannerReservationUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", RESERVATION.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "planner_reservation".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PlannerToolbarForm`.
struct SearchForm(Arc<FormContext>);

impl FormTypeInterface for SearchForm {
    fn class(&self) -> &'static str {
        SEARCH_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        add_all(builder, people(&self.0)?)?;
        let choices = Planning::CHOICES.into_iter();
        let choices = choices.map(|(label, choice)| (label, Value::from(choice.value())));
        let planning = php_array![
            "label" => "planner.planning_filter",
            "required" => false,
            "placeholder" => false,
            "search" => false,
            "choices" => choices.collect::<PhpArray>(),
        ];
        let columns = php_array![
            "planner.order_name" => BY_NAME,
            "planner.order_free_hours" => BY_FREE_HOURS,
        ];
        add_all(
            builder,
            [
                ("planning", choice_type::CLASS, planning),
                (
                    "orderBy",
                    choice_type::CLASS,
                    php_array!["search" => false, "label" => "orderBy", "choices" => columns],
                ),
                ("page", hidden_type::CLASS, php_array!["empty_data" => 1]),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The data of the search form for a new query. `teams` has the teams that
/// are selected first.
pub(crate) fn search_data(query: &PlannerQuery, teams: Vec<Object>) -> Value {
    StdClass::object(php_array![
        "users" => PhpArray::new(),
        "teams" => PhpArray::list(teams.into_iter().map(Value::Object)),
        "planning" => query.planning.value(),
        "orderBy" => query.base.order_by.as_str(),
        "page" => query.base.page,
    ])
}

/// The ids of the entities in a field.
fn selected_ids(form: &FormRef, name: &str) -> Result<Vec<i64>, Error> {
    if !form.has(name) {
        return Ok(Vec::new());
    }
    let entities = selected(&form.get(name)?.get_data()?)?;
    let ids: Result<_, Thrown> = entities.iter().map(id).collect();
    Ok(ids?)
}

/// Puts the submitted data in the query.
pub(crate) fn apply(form: &FormRef, query: &mut PlannerQuery) -> Result<(), Error> {
    let values = valid_values(form)?;
    apply_base(&values, &mut query.base);
    query.planning = Planning::from_value(&text_option(&values, "planning"));
    query.users = selected_ids(form, "users")?;
    query.teams = selected_ids(form, "teams")?;
    Ok(())
}

/// `HolidayCalendarType`.
struct CalendarType(Arc<FormContext>);

/// An error for the options.
fn refused(error: Thrown) -> symfony_options_resolver::Error {
    symfony_options_resolver::Error::other(error.class, error.message)
}

impl CalendarType {
    fn locale(&self) -> String {
        self.0.translator.get_locale()
    }
}

impl FormTypeInterface for CalendarType {
    fn class(&self) -> &'static str {
        CALENDAR_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, USER_OVERRIDE, &["bool"], false)?;
        let locale = self.locale();
        let choices = DefaultValue::lazy(move |options| {
            let is_preference = options.offset_get(USER_OVERRIDE)?.is_truthy();
            let first = is_preference.then(|| Value::from(NONE));
            let codes = calendars(&locale).map_err(refused)?;
            let codes = codes.into_iter().map(|(code, _)| Value::from(code));
            Ok(PhpArray::list(first.into_iter().chain(codes)).into())
        });
        let (context, locale) = (Arc::clone(&self.0), self.locale());
        let label = Callable::new(move |arguments| {
            let code = arguments.first().map_or_else(String::new, |code| {
                code.to_php_string()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            });
            if code == NONE {
                let none = "planner.holidays.none";
                let text = context.translator.trans(
                    Some(none.as_bytes()),
                    &PhpArray::new(),
                    None,
                    None,
                )?;
                return Ok(Value::String(text));
            }
            Ok(calendar_name(&code, &locale)?.into())
        });
        let placeholder = DefaultValue::lazy(|options| {
            let is_preference = options.offset_get(USER_OVERRIDE)?.is_truthy();
            Ok(if is_preference {
                "planner.holidays.organisation_default"
            } else {
                "planner.holidays.none"
            }
            .into())
        });
        set_defaults(
            resolver,
            [
                ("required", false.into()),
                ("choice_translation_domain", false.into()),
                ("choices", choices),
                ("choice_label", label.to_value().into()),
                ("placeholder", placeholder),
                ("translation_domain", "messages".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `HolidayCalendarPreferenceType`.
struct CalendarPreferenceType;

impl FormTypeInterface for CalendarPreferenceType {
    fn class(&self) -> &'static str {
        CALENDAR_PREFERENCE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(CALENDAR_TYPE.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [(USER_OVERRIDE, true.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `HolidayObservancesType`.
struct ObservancesType(Arc<FormContext>);

impl FormTypeInterface for ObservancesType {
    fn class(&self) -> &'static str {
        OBSERVANCES_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |stored| {
                let keys = parse_observances(stored).into_iter();
                Ok(PhpArray::list(keys.map(Value::from)).into())
            },
            |keys| {
                let Value::Array(keys) = keys else {
                    return Ok(Value::Null);
                };
                let keys = keys.values().filter_map(|key| match key {
                    Value::String(key) => Some(key.to_string_lossy().into_owned()),
                    _ => None,
                });
                let keys = keys.collect::<Vec<_>>().join(",");
                // `null` deletes the setting.
                Ok(if keys.is_empty() {
                    Value::Null
                } else {
                    keys.into()
                })
            },
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut names = observances(&self.0.translator.get_locale())?;
        // A stored key that is not known stays in the list.
        for key in parse_observances(&self.0.configuration.find(SETTING_OBSERVANCES)) {
            if !names.iter().any(|(known, _)| *known == key) {
                names.push((key.clone(), key));
            }
        }
        let choices = names.iter().map(|(key, _)| Value::from(key.as_str()));
        let choices = PhpArray::list(choices);
        let label = Callable::new(move |arguments| {
            let key = arguments.first().cloned().unwrap_or_default();
            let name = names.iter().find(|(known, _)| key == known.as_str().into());
            Ok(name.map_or(key, |(_, name)| name.as_str().into()))
        });
        set_defaults(
            resolver,
            [
                ("multiple", true.into()),
                ("required", false.into()),
                ("choice_translation_domain", false.into()),
                ("choices", choices.into()),
                ("choice_label", label.to_value().into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
