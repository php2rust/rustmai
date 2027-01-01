//! `Entity/GoogleCalendarAccount.php` and its repository.

use std::sync::Arc;

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, read_text, text, write};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use kimai_rs::repository::objects;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use crate::rules::trim;

/// `GoogleCalendarAccount::class`.
pub(crate) const ACCOUNT: &str = "KimaiPlugin\\GoogleCalendarBundle\\Entity\\GoogleCalendarAccount";

/// The calendar that each account has.
pub(crate) const PRIMARY: &str = "primary";
/// The minutes that a task takes.
const TASK_DURATION: i64 = 30;
const LONGEST_TASK: i64 = 1440;
const LONGEST_ID: i64 = 255;

pub(crate) const ENTITY: EntityClass = EntityClass {
    class: ACCOUNT,
    mapping,
    methods,
    rules,
};

fn mapping() {
    let duration = column("task_duration", "integer");
    let properties = vec![
        Property::id(),
        Property::many_to_one("user", USER, None, join_column(false, "CASCADE")),
        Property::text("googleEmail", "google_email", 180, true),
        Property::long_text("accessToken", "access_token"),
        Property::long_text("refreshToken", "refresh_token"),
        Property::changed_at("tokenExpiresAt", "token_expires_at"),
        Property::text("calendarId", "calendar_id", LONGEST_ID, false).starts_with(PRIMARY.into()),
        Property::flag("syncEvents", "sync_events", true),
        Property::flag("syncTasks", "sync_tasks", false),
        Property::with_default("taskDuration", "int", TASK_DURATION.into(), duration),
        Property::flag("skipDeclined", "skip_declined", true),
        Property::flag("skipFree", "skip_free", false),
        Property::long_text("mappingRules", "mapping_rules"),
    ];
    let attributes = class_attributes(ACCOUNT, "kimai2_google_calendar_accounts");
    declare(ACCOUNT, attributes, properties);
}

fn methods() {
    for (name, property) in [
        ("getGoogleEmail", "googleEmail"),
        ("getCalendarId", "calendarId"),
        ("isSyncEvents", "syncEvents"),
        ("isSyncTasks", "syncTasks"),
        ("getTaskDuration", "taskDuration"),
        ("isSkipDeclined", "skipDeclined"),
        ("isSkipFree", "skipFree"),
        ("getMappingRules", "mappingRules"),
    ] {
        getter(ACCOUNT, name, property);
    }
    for (name, property) in [
        ("setSyncEvents", "syncEvents"),
        ("setSyncTasks", "syncTasks"),
        ("setSkipDeclined", "skipDeclined"),
        ("setSkipFree", "skipFree"),
        ("setMappingRules", "mappingRules"),
    ] {
        setter(ACCOUNT, name, property);
    }
    let connected = method(|this, _| Ok(is_connected(this)?.into()));
    register_method(ACCOUNT, "isConnected", connected);
    let calendar = void_method(|this, call| {
        let id = text(&call.argument(0)).unwrap_or_default();
        let id = match trim(&id) {
            "" | "0" => PRIMARY,
            id => id,
        };
        write(this, "calendarId", id.into())
    });
    register_method(ACCOUNT, "setCalendarId", calendar);
    let duration = void_method(|this, call| {
        let minutes = Some(call.argument(0)).filter(|minutes| !minutes.is_null());
        write(
            this,
            "taskDuration",
            minutes.unwrap_or_else(|| TASK_DURATION.into()),
        )
    });
    register_method(ACCOUNT, "setTaskDuration", duration);
}

fn rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let filled = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("calendarId", Arc::new(filled))?;
    let length = Length::new(LengthOptions {
        max: Some(LONGEST_ID),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint("calendarId", Arc::new(length))?;
    let range = Range::new(RangeOptions {
        min: Value::Int(1),
        max: Value::Int(LONGEST_TASK),
        ..RangeOptions::default()
    })?;
    metadata.add_property_constraint("taskDuration", Arc::new(range))?;
    Ok(())
}

/// `isConnected()`.
pub(crate) fn is_connected(account: &Object) -> Result<bool, Thrown> {
    Ok(!read_text(account, "refreshToken")?.is_empty())
}

/// `isSyncEvents()`, `isSkipFree()` and the others.
pub(crate) fn is_on(account: &Object, property: &str) -> Result<bool, Thrown> {
    Ok(read(account, property)?.is_truthy())
}

/// `getTokenExpiresAt()`.
pub(crate) fn expires_at(account: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(account, "tokenExpiresAt")?))
}

/// `setTokenExpiresAt()` for a time from now.
pub(crate) fn set_expires_in(account: &Object, seconds: i64) -> Result<(), Thrown> {
    let time = utc_date(&format!("{seconds:+} seconds"))?;
    write(account, "tokenExpiresAt", Value::new_object(time))
}

/// `disconnect()`.
pub(crate) fn disconnect(account: &Object) -> Result<(), Thrown> {
    let names = [
        "accessToken",
        "refreshToken",
        "tokenExpiresAt",
        "googleEmail",
    ];
    let mut names = names.iter();
    names.try_for_each(|name| write(account, name, Value::Null))
}

/// `findByUser($user)`.
pub(crate) fn find(database: &RequestDatabase, user: i64) -> Result<Option<Object>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["a".into()])?
        .from(ACCOUNT, "a", None)?
        .and_where(vec!["a.user = :user".into()])?
        .set_parameter("user", user, None);
    Ok(objects(&builder)?.into_iter().next())
}

/// `new GoogleCalendarAccount($user)`.
pub(crate) fn new(user: Object) -> Result<Object, Thrown> {
    let account = construct(ACCOUNT, &[])?;
    write(&account, "user", Value::Object(user))?;
    Ok(account)
}

/// `save($account)`, also for a link.
pub(crate) fn save(database: &RequestDatabase, entity: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    manager.persist(entity)?;
    run_now(manager.flush())
}
