//! `Entity/PersonalTask.php`.

use std::sync::Arc;

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::{read, read_text, write};
use kimai_rs::doctrine::mapping::property::{Property, column, declare_info};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, USER};
use kimai_rs::doctrine::methods::{getter, setter, text_setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::mapping::attributes::{
    ClassAttributes, Entity, HasLifecycleCallbacks, JoinColumnProperties, PreUpdate, Table,
};
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, MethodInfo};
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::choice::{Choice, ChoiceOptions};
use symfony_validator::constraints::comparisons::PositiveOrZero;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// `PersonalTask::class`.
pub(crate) const TASK: &str = "KimaiPlugin\\PersonalTasksBundle\\Entity\\PersonalTask";

/// The keys and the names of a list of choices.
pub(crate) type Choices = &'static [(&'static str, &'static str)];

/// `PersonalTask::STATUSES`.
pub(crate) const STATUSES: Choices = &[
    ("backlog", "Backlog"),
    (TODO, "Pendiente"),
    ("in_progress", "En progreso"),
    ("done", "Completada"),
];
const TODO: &str = "todo";

/// `PersonalTask::PRIORITIES`.
pub(crate) const PRIORITIES: Choices = &[("low", "Baja"), (NORMAL, "Normal"), ("high", "Alta")];
const NORMAL: &str = "normal";

const TITLE_LENGTH: i64 = 180;

pub(crate) static ENTITIES: [EntityClass; 1] = [EntityClass {
    class: TASK,
    mapping,
    methods,
    rules,
}];

/// The `#[ORM\...]` attributes.
fn mapping() {
    let join = |name: &str, nullable, on_delete: &str| JoinColumnProperties {
        nullable: Some(nullable),
        on_delete: on_delete.into(),
        ..JoinColumnProperties::named(name, "id")
    };
    let project = join("project_id", true, "SET NULL");
    let activity = join("activity_id", true, "SET NULL");
    let date = |name, column_name| {
        let column = column(column_name, "datetime_immutable");
        Property::nullable(name, "DateTimeImmutable", vec![column.into()])
    };
    let properties = vec![
        Property::id(),
        Property::many_to_one("user", USER, None, join("user_id", false, "CASCADE")),
        Property::many_to_one("project", PROJECT, None, project),
        Property::many_to_one("activity", ACTIVITY, None, activity),
        Property::text("title", "title", TITLE_LENGTH, false).starts_with("".into()),
        Property::long_text("description", "description"),
        Property::text("status", "status", 24, false).starts_with(TODO.into()),
        Property::text("priority", "priority", 16, false).starts_with(NORMAL.into()),
        Property::optional("dueDate", "DateTimeImmutable", "due_date", "date_immutable"),
        Property::optional("estimatedMinutes", "int", "estimated_minutes", "integer"),
        date("createdAt", "created_at"),
        date("updatedAt", "updated_at"),
    ];
    let attributes = ClassAttributes::new(TASK)
        .class(Table {
            name: Some("kimai2_personal_tasks".into()),
            ..Table::default()
        })
        .class(Entity::default())
        .class(HasLifecycleCallbacks)
        .method("touchUpdatedAt", [PreUpdate.into()]);
    let info = ClassInfo::class(TASK).method(MethodInfo::new("touchUpdatedAt"));
    declare_info(TASK, info, attributes, properties);
}

/// `touchUpdatedAt()`.
fn touch(task: &Object) -> Result<(), Thrown> {
    write(task, "updatedAt", Value::new_object(utc_date("now")?))
}

/// The name of a choice, or its key.
fn label(task: &Object, property: &str, choices: Choices) -> Result<Value, Thrown> {
    let key = read_text(task, property)?;
    let known = choices.iter().find(|(known, _)| *known == key);
    Ok(known.map_or_else(|| key.clone().into(), |(_, name)| (*name).into()))
}

/// `getFormattedEstimate()`.
fn estimate(task: &Object) -> Result<Value, Thrown> {
    let minutes = read(task, "estimatedMinutes")?;
    if minutes.is_null() {
        return Ok(Value::Null);
    }
    let minutes = to_int(&minutes);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let text = match (hours > 0, minutes > 0) {
        (true, true) => format!("{hours}h {minutes}m"),
        (true, false) => format!("{hours}h"),
        (false, _) => format!("{minutes}m"),
    };
    Ok(text.into())
}

/// The methods for the forms and the templates.
fn methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getUser", "user"),
        ("getProject", "project"),
        ("getActivity", "activity"),
        ("getTitle", "title"),
        ("getDescription", "description"),
        ("getStatus", "status"),
        ("getPriority", "priority"),
        ("getDueDate", "dueDate"),
        ("getEstimatedMinutes", "estimatedMinutes"),
        ("getCreatedAt", "createdAt"),
        ("getUpdatedAt", "updatedAt"),
    ] {
        getter(TASK, name, property);
    }
    for (name, property) in [
        ("setProject", "project"),
        ("setActivity", "activity"),
        ("setDescription", "description"),
        ("setDueDate", "dueDate"),
        ("setEstimatedMinutes", "estimatedMinutes"),
    ] {
        setter(TASK, name, property);
    }
    for (name, property) in [
        ("setTitle", "title"),
        ("setStatus", "status"),
        ("setPriority", "priority"),
    ] {
        text_setter(TASK, name, property);
    }
    for (name, property, choices) in [
        ("getStatusLabel", "status", STATUSES),
        ("getPriorityLabel", "priority", PRIORITIES),
    ] {
        let label = method(move |this, _| label(this, property, choices));
        register_method(TASK, name, label);
    }
    let formatted = method(|this, _| estimate(this));
    register_method(TASK, "getFormattedEstimate", formatted);
    let touched = void_method(|this, _| touch(this));
    register_method(TASK, "touchUpdatedAt", touched);
}

/// The `#[Assert\...]` attributes.
fn rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let filled = NotBlank::new(NotBlankOptions {
        message: Some("El título es obligatorio.".to_owned()),
        ..NotBlankOptions::default()
    });
    metadata.add_property_constraint("title", Arc::new(filled))?;
    let length = Length::new(LengthOptions {
        max: Some(TITLE_LENGTH),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint("title", Arc::new(length))?;
    for (property, choices) in [("status", STATUSES), ("priority", PRIORITIES)] {
        let keys = choices.iter().map(|(key, _)| Value::from(*key));
        let known = Choice::new(ChoiceOptions {
            choices: Some(PhpArray::list(keys)),
            ..ChoiceOptions::default()
        });
        metadata.add_property_constraint(property, Arc::new(known))?;
    }
    let minutes = PositiveOrZero::new(ZeroComparisonOptions::default());
    metadata.add_property_constraint("estimatedMinutes", Arc::new(minutes))?;
    Ok(())
}

/// `new PersonalTask($user)`.
pub(crate) fn new_task(user: Object) -> Result<Object, Thrown> {
    let task = construct(TASK, &[])?;
    write(&task, "user", Value::Object(user))?;
    let now = Value::new_object(utc_date("now")?);
    write(&task, "createdAt", now.clone())?;
    write(&task, "updatedAt", now)?;
    Ok(task)
}
