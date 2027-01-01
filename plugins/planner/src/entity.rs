//! `Entity/PlannedActivity.php`, `Entity/Reservation.php` and
//! `Entity/CalendarFeedToken.php`.

use std::sync::Arc;

use kimai_rs::color;
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{id_of, read, related, text, write};
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use kimai_rs::validator::hex_color::HexColor;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::abstract_comparison::{
    ComparisonOptions, ZeroComparisonOptions,
};
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::comparisons::{GreaterThanOrEqual, LessThanOrEqual, Positive};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// `PlannedActivity::class`.
pub(crate) const PLANNED_ACTIVITY: &str = "KimaiPlugin\\PlannerBundle\\Entity\\PlannedActivity";
/// `Reservation::class`.
pub(crate) const RESERVATION: &str = "KimaiPlugin\\PlannerBundle\\Entity\\Reservation";
/// `CalendarFeedToken::class`.
pub(crate) const FEED_TOKEN: &str = "KimaiPlugin\\PlannerBundle\\Entity\\CalendarFeedToken";

/// The format of a day.
pub(crate) const DAY: &str = "Y-m-d";
const MOST_HOURS: f64 = 24.0;
const DAYS_PER_WEEK: i64 = 7;

pub(crate) static ENTITIES: [EntityClass; 3] = [
    EntityClass {
        class: RESERVATION,
        mapping: map_reservation,
        methods: reservation_methods,
        rules: reservation_rules,
    },
    EntityClass {
        class: PLANNED_ACTIVITY,
        mapping: map_activity,
        methods: activity_methods,
        rules: activity_rules,
    },
    EntityClass {
        class: FEED_TOKEN,
        mapping: map_token,
        methods: token_methods,
        rules: |_| Ok(()),
    },
];

fn map_reservation() {
    let properties = vec![
        Property::id(),
        Property::text("name", "name", 100, true),
        Property::flag("archived", "archived", false),
        Property::with_default("position", "int", 0.into(), column("position", "integer")),
        Property::color(),
    ];
    let attributes = class_attributes(RESERVATION, "kimai2_planner_reservations");
    declare(RESERVATION, attributes, properties);
}

fn map_activity() {
    let hours = php2rs_doctrine_orm::mapping::attributes::Column {
        nullable: true,
        ..column("hours_per_day", "float")
    };
    let part =
        |name, class, rule| Property::many_to_one(name, class, None, join_column(true, rule));
    let properties = vec![
        Property::id(),
        Property::many_to_one("user", USER, None, join_column(false, "CASCADE")),
        Property::optional("begin", "DateTime", "date_begin", "date"),
        Property::optional("end", "DateTime", "date_end", "date"),
        part("customer", CUSTOMER, "CASCADE"),
        part("project", PROJECT, "CASCADE"),
        Property::text("title", "title", 255, true),
        Property::nullable("hoursPerDay", "float", vec![hours.into()]).starts_with(8.0.into()),
        Property::flag("timeOff", "time_off", false),
        Property::long_text("comment", "comment"),
        Property::text("recurrenceGroup", "recurrence_group", 64, true),
        Property::flag("tentative", "tentative", false),
        part("reservation", RESERVATION, "RESTRICT"),
        Property::color(),
    ];
    let attributes = class_attributes(PLANNED_ACTIVITY, "kimai2_planned_activities");
    declare(PLANNED_ACTIVITY, attributes, properties);
}

/// PHP has a one-to-one relation here. The table permits only one row for a
/// user.
fn map_token() {
    let properties = vec![
        Property::id(),
        Property::many_to_one("user", USER, None, join_column(false, "CASCADE")),
        Property::text("token", "token", 64, false),
        Property::flag("hashed", "hashed", false),
        Property::optional("includeComments", "bool", "include_comments", "boolean"),
    ];
    let attributes = class_attributes(FEED_TOKEN, "kimai2_planner_calendar_tokens");
    declare(FEED_TOKEN, attributes, properties);
}

/// If a property with a yes or no is on.
pub(crate) fn is_on(entity: &Object, property: &str) -> Result<bool, Thrown> {
    Ok(read(entity, property)?.is_truthy())
}

/// `getColor()`: the own color, if it is not the one of Kimai.
fn own_color(entity: &Object) -> Result<Option<String>, Thrown> {
    Ok(text(&read(entity, "color")?).filter(|color| color != color::DEFAULT))
}

/// `getColorSafe()` of a reservation.
fn reservation_color(reservation: &Object) -> Result<String, Thrown> {
    let color = own_color(reservation)?;
    let name = text(&read(reservation, "name")?).unwrap_or_default();
    Ok(color.unwrap_or_else(|| color::for_text(&name).to_owned()))
}

/// Registers `getColor()` and `setColor($color)`.
fn color_methods(class: &str) {
    let get = method(|this, _| Ok(own_color(this)?.map_or(Value::Null, Value::from)));
    register_method(class, "getColor", get);
    setter(class, "setColor", "color");
}

fn reservation_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getName", "name"),
        ("isArchived", "archived"),
        ("getPosition", "position"),
    ] {
        getter(RESERVATION, name, property);
    }
    let name = void_method(|this, call| {
        let name = text(&call.argument(0));
        let name = name.map(|name| trim(&name).to_owned());
        write(this, "name", name.map_or(Value::Null, Value::from))
    });
    register_method(RESERVATION, "setName", name);
    color_methods(RESERVATION);
    let color = method(|this, _| Ok(reservation_color(this)?.into()));
    register_method(RESERVATION, "getColorSafe", color);
}

/// `trim($text)`.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}'])
}

/// `isProjectWork()`: neither time off nor reserved time.
pub(crate) fn is_project_work(activity: &Object) -> Result<bool, Thrown> {
    Ok(!is_on(activity, "timeOff")? && read(activity, "reservation")?.is_null())
}

/// `isTentative()`.
pub(crate) fn is_tentative(activity: &Object) -> Result<bool, Thrown> {
    Ok(is_on(activity, "tentative")? && is_project_work(activity)?)
}

/// `isRecurring()`.
pub(crate) fn is_recurring(activity: &Object) -> Result<bool, Thrown> {
    let group = text(&read(activity, "recurrenceGroup")?);
    Ok(group.is_some_and(|group| !group.is_empty()))
}

/// `getName()`: the name of the project, of the customer or of the
/// reservation, or the old title.
pub(crate) fn name_of(activity: &Object) -> Result<Option<String>, Thrown> {
    for part in ["project", "customer", "reservation"] {
        if let Some(part) = related(activity, part)?
            && let Some(name) = text(&read(&part, "name")?)
        {
            return Ok(Some(name));
        }
    }
    Ok(text(&read(activity, "title")?))
}

/// `getColorSafe()`.
pub(crate) fn color_of(activity: &Object) -> Result<String, Thrown> {
    if let Some(reservation) = related(activity, "reservation")? {
        return reservation_color(&reservation);
    }
    let color = own_color(activity)?;
    let name = name_of(activity)?.unwrap_or_default();
    Ok(color.unwrap_or_else(|| color::for_text(&name).to_owned()))
}

/// One of the two days of an activity.
pub(crate) fn date(activity: &Object, property: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(activity, property)?))
}

/// The two days of an activity, if it has both.
pub(crate) fn dates(activity: &Object) -> Result<Option<[DateTimeImmutable; 2]>, Thrown> {
    Ok(date(activity, "begin")?
        .zip(date(activity, "end")?)
        .map(Into::into))
}

/// `new \DateTime($date->format('Y-m-d'))`.
pub(crate) fn midnight(day: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(day, None).map_err(|error| thrown(&error))
}

/// The number of days from one day to another, which can be negative.
pub(crate) fn days_between(
    from: &DateTimeImmutable,
    to: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let day = |date: &DateTimeImmutable| kimai_rs::date_time_factory::utc_date(&date.format(DAY));
    let seconds = day(to)?.get_timestamp() - day(from)?.get_timestamp();
    Ok(seconds / 86400)
}

/// `getDaysCount()`.
pub(crate) fn days_count(activity: &Object) -> Result<i64, Thrown> {
    Ok(match dates(activity)? {
        Some([begin, end]) => days_between(&begin, &end)?.abs() + 1,
        None => 0,
    })
}

/// `clearProjectWork()`.
fn clear_project_work(activity: &Object) -> Result<(), Thrown> {
    for property in ["customer", "project", "title"] {
        write(activity, property, Value::Null)?;
    }
    write(activity, "tentative", Value::Bool(false))
}

/// `setTentative($tentative)`.
pub(crate) fn set_tentative(activity: &Object, tentative: bool) -> Result<(), Thrown> {
    let tentative = tentative && is_project_work(activity)?;
    write(activity, "tentative", Value::Bool(tentative))
}

/// The properties that `copyPlanningTo()` copies.
const PLANNING: [&str; 10] = [
    "user",
    "customer",
    "project",
    "title",
    "reservation",
    "timeOff",
    "hoursPerDay",
    "color",
    "comment",
    "tentative",
];

/// `copyPlanningTo($target)`: all but the days and the series.
pub(crate) fn copy_planning(activity: &Object, target: &Object) -> Result<(), Thrown> {
    for property in PLANNING {
        write(target, property, read(activity, property)?)?;
    }
    Ok(())
}

/// A date in the property of an entity.
pub(crate) fn set_date(
    activity: &Object,
    property: &str,
    date: &DateTimeImmutable,
) -> Result<(), Thrown> {
    write(activity, property, DateTime::object(date.clone()))
}

/// The id of a part of the activity.
fn part_id(activity: &Object, part: &str) -> Result<Option<i64>, Thrown> {
    let part = related(activity, part)?;
    Ok(part.as_ref().map(id_of).transpose()?.flatten())
}

/// `isJoinableWith($next)`: if the other activity is the same work from the
/// day after this one.
pub(crate) fn is_joinable(activity: &Object, next: &Object) -> Result<bool, Thrown> {
    if id_of(activity)? == id_of(next)? {
        return Ok(false);
    }
    let (Some([begin, end]), Some([next_begin, next_end])) = (dates(activity)?, dates(next)?)
    else {
        return Ok(false);
    };
    if modify(&end, "+1 day")?.format(DAY) != next_begin.format(DAY)
        || is_recurring(activity)? && days_between(&begin, &next_end)?.abs() >= DAYS_PER_WEEK
    {
        return Ok(false);
    }
    for part in ["user", "customer", "project", "reservation"] {
        if part_id(activity, part)? != part_id(next, part)? {
            return Ok(false);
        }
    }
    for property in ["title", "timeOff", "recurrenceGroup"] {
        if read(activity, property)? != read(next, property)? {
            return Ok(false);
        }
    }
    let hours = |activity| Ok::<_, Thrown>(hours_per_day(activity)?.map(f64::to_bits));
    let comment = |activity| Ok::<_, Thrown>(text(&read(activity, "comment")?).unwrap_or_default());
    let flag = is_tentative(next)?;
    Ok(hours(activity)? == hours(next)?
        && is_on(activity, "tentative")? == flag
        && own_color(activity)? == own_color(next)?
        && comment(activity)? == comment(next)?)
}

/// `getHoursPerDay()`.
pub(crate) fn hours_per_day(activity: &Object) -> Result<Option<f64>, Thrown> {
    let hours = read(activity, "hoursPerDay")?;
    Ok((!hours.is_null()).then(|| to_float(&hours)))
}

fn activity_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getUser", "user"),
        ("getBegin", "begin"),
        ("getEnd", "end"),
        ("getCustomer", "customer"),
        ("getProject", "project"),
        ("getTitle", "title"),
        ("getHoursPerDay", "hoursPerDay"),
        ("isTimeOff", "timeOff"),
        ("getReservation", "reservation"),
        ("getComment", "comment"),
        ("getRecurrenceGroup", "recurrenceGroup"),
    ] {
        getter(PLANNED_ACTIVITY, name, property);
    }
    for (name, property) in [
        ("setUser", "user"),
        ("setBegin", "begin"),
        ("setEnd", "end"),
        ("setCustomer", "customer"),
        ("setProject", "project"),
        ("setHoursPerDay", "hoursPerDay"),
        ("setComment", "comment"),
    ] {
        setter(PLANNED_ACTIVITY, name, property);
    }
    color_methods(PLANNED_ACTIVITY);
    activity_switches();
    activity_answers();
}

/// `setTimeOff($timeOff)`: time off has no customer, project or reservation.
pub(crate) fn set_time_off(activity: &Object, is_off: bool) -> Result<(), Thrown> {
    write(activity, "timeOff", Value::Bool(is_off))?;
    if is_off {
        clear_project_work(activity)?;
        write(activity, "reservation", Value::Null)?;
    }
    Ok(())
}

/// `setReservation($reservation)`: reserved time has no customer, project or
/// color.
pub(crate) fn set_reservation(
    activity: &Object,
    reservation: Option<&Object>,
) -> Result<(), Thrown> {
    let value = reservation.cloned().map_or(Value::Null, Value::Object);
    write(activity, "reservation", value)?;
    if reservation.is_some() {
        clear_project_work(activity)?;
        write(activity, "color", Value::Null)?;
        write(activity, "timeOff", Value::Bool(false))?;
    }
    Ok(())
}

/// The setters that change more than one property.
fn activity_switches() {
    let time_off = void_method(|this, call| set_time_off(this, call.argument(0).is_truthy()));
    register_method(PLANNED_ACTIVITY, "setTimeOff", time_off);
    let reservation = void_method(|this, call| set_reservation(this, call.argument(0).as_object()));
    register_method(PLANNED_ACTIVITY, "setReservation", reservation);
    let tentative = void_method(|this, call| set_tentative(this, call.argument(0).is_truthy()));
    register_method(PLANNED_ACTIVITY, "setTentative", tentative);
}

/// The methods without a property of their own.
fn activity_answers() {
    for (name, answer) in [
        ("isTentative", is_tentative as fn(&Object) -> _),
        ("isRecurring", is_recurring),
        ("isProjectWork", is_project_work),
        ("isWholeDay", |this| {
            Ok(is_on(this, "timeOff")? && hours_per_day(this)?.is_none())
        }),
        ("hasComment", |this| {
            let comment = text(&read(this, "comment")?);
            Ok(comment.is_some_and(|comment| !comment.is_empty()))
        }),
    ] {
        let answer = method(move |this, _| Ok(Value::Bool(answer(this)?)));
        register_method(PLANNED_ACTIVITY, name, answer);
    }
    let name = method(|this, _| Ok(name_of(this)?.map_or(Value::Null, Value::from)));
    register_method(PLANNED_ACTIVITY, "getName", name);
    let color = method(|this, _| Ok(color_of(this)?.into()));
    register_method(PLANNED_ACTIVITY, "getColorSafe", color);
    let days = method(|this, _| Ok(days_count(this)?.into()));
    register_method(PLANNED_ACTIVITY, "getDaysCount", days);
}

fn token_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getUser", "user"),
        ("getToken", "token"),
        ("isHashed", "hashed"),
        ("getIncludeComments", "includeComments"),
    ] {
        getter(FEED_TOKEN, name, property);
    }
}

/// `new PlannedActivity()`: from today to today.
pub(crate) fn new_activity() -> Result<Object, Thrown> {
    let activity = construct(PLANNED_ACTIVITY, &[])?;
    let today = midnight("today")?;
    set_date(&activity, "begin", &today)?;
    set_date(&activity, "end", &today)?;
    Ok(activity)
}

fn reservation_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("name")))?;
    let filled = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("name", Arc::new(filled))?;
    metadata.add_property_constraint("name", at_most(100)?)?;
    metadata.add_property_constraint("color", Arc::new(HexColor::new()))?;
    Ok(())
}

fn at_most(max: i64) -> Result<Arc<Length>, Error> {
    let options = LengthOptions {
        max: Some(max),
        ..LengthOptions::default()
    };
    Ok(Arc::new(Length::new(options)?))
}

/// A violation of the callbacks.
fn refuse(context: &mut ExecutionContext, message: &str, path: &str) -> Result<(), Error> {
    context
        .build_violation(message)?
        .at_path(path)
        .set_translation_domain("validators")
        .add_violation()
}

/// `validateRequiredFields($context)`.
fn needs_fields() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        let Some(activity) = value.as_object() else {
            return Ok(());
        };
        if is_on(activity, "timeOff")? {
            return Ok(());
        }
        let message = "This value should not be null.";
        if is_project_work(activity)? && read(activity, "customer")?.is_null() {
            refuse(context, message, "customer")?;
        }
        if read(activity, "hoursPerDay")?.is_null() {
            refuse(context, message, "hoursPerDay")?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

/// `validateProjectBelongsToCustomer($context)`.
fn needs_project_of_customer() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        let Some(activity) = value.as_object() else {
            return Ok(());
        };
        let (Some(project), Some(customer)) = (
            related(activity, "project")?,
            related(activity, "customer")?,
        ) else {
            return Ok(());
        };
        if part_id(&project, "customer")? != id_of(&customer)? {
            let message = "The project does not belong to the selected customer.";
            refuse(context, message, "project")?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

fn activity_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(needs_fields()))?;
    metadata.add_constraint(Arc::new(needs_project_of_customer()))?;
    for property in ["user", "begin", "end"] {
        let is_set = Arc::new(NotNull::default_constraint());
        metadata.add_property_constraint(property, is_set)?;
    }
    let after_begin = GreaterThanOrEqual::new(ComparisonOptions {
        property_path: Some("begin".to_owned()),
        ..ComparisonOptions::default()
    })?;
    metadata.add_property_constraint("end", Arc::new(after_begin))?;
    metadata.add_property_constraint("title", at_most(255)?)?;
    let positive = Positive::new(ZeroComparisonOptions::default());
    metadata.add_property_constraint("hoursPerDay", Arc::new(positive))?;
    let in_a_day = LessThanOrEqual::new(ComparisonOptions {
        value: MOST_HOURS.into(),
        ..ComparisonOptions::default()
    })?;
    metadata.add_property_constraint("hoursPerDay", Arc::new(in_a_day))?;
    metadata.add_property_constraint("color", Arc::new(HexColor::new()))?;
    Ok(())
}
