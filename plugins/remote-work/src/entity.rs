//! `Entity/RemoteWork.php`: a day that a user does not work in the office.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, read_text, write};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::doctrine::mapping::property::{Property, class_attributes, column, declare};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::mapping::attributes::JoinColumnProperties;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_validator::constraints::choice::{Choice, ChoiceOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use crate::kind::{BUSINESS_TRIP, HOME_OFFICE};
use crate::rules;

/// `RemoteWork::class`.
pub(crate) const REMOTE_WORK: &str = "KimaiPlugin\\RemoteWorkBundle\\Entity\\RemoteWork";

/// The values of `status`.
pub(crate) const NEW: &str = "new";
pub(crate) const APPROVED: &str = "approved";
pub(crate) const REJECTED: &str = "rejected";

const COMMENT_LENGTH: i64 = 250;

pub(crate) static ENTITIES: [EntityClass; 1] = [EntityClass {
    class: REMOTE_WORK,
    mapping,
    methods,
    rules,
}];

fn mapping() {
    let user = |name, column_name, nullable, on_delete: &str| {
        let join = JoinColumnProperties {
            nullable: Some(nullable),
            on_delete: on_delete.into(),
            ..JoinColumnProperties::named(column_name, "id")
        };
        Property::many_to_one(name, USER, None, join)
    };
    let date = |name, column_name, kind| {
        let column = column(column_name, kind);
        Property::nullable(name, "DateTimeImmutable", vec![column.into()])
    };
    let properties = vec![
        Property::id(),
        user("user", "user_id", false, "CASCADE"),
        Property::text("type", "type", 30, false).starts_with(HOME_OFFICE.into()),
        date("date", "date", "date_immutable"),
        Property::flag("halfDay", "half_day", false),
        Property::text("comment", "comment", COMMENT_LENGTH, false).starts_with("".into()),
        Property::text("status", "status", 20, false).starts_with(NEW.into()),
        user("createdBy", "created_by", true, "SET NULL"),
        date("createdDate", "created_date", "datetime_immutable"),
        user("approvedBy", "approved_by", true, "SET NULL"),
        Property::changed_at("approvedDate", "approved_date"),
        // The form has the last day here.
        Property::unmapped("end", "DateTimeInterface", Value::Null),
    ];
    let attributes = class_attributes(REMOTE_WORK, "kimai2_remote_work");
    declare(REMOTE_WORK, attributes, properties);
}

/// `getDate()`.
pub(crate) fn date(work: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(work, "date")?))
}

/// `setDate($date)`.
pub(crate) fn set_date(work: &Object, date: Option<DateTimeImmutable>) -> Result<(), Thrown> {
    write(work, "date", date.map_or(Value::Null, Value::new_object))
}

/// `$work->getStatus() === $status`.
pub(crate) fn has_status(work: &Object, status: &str) -> Result<bool, Thrown> {
    Ok(read_text(work, "status")? == status)
}

/// `isHomeoffice()`.
pub(crate) fn is_home_office(work: &Object) -> Result<bool, Thrown> {
    Ok(read_text(work, "type")? == HOME_OFFICE)
}

/// Declares a method that tells if a property has a text.
fn compare(name: &'static str, property: &'static str, text: &'static str) {
    let is_equal = method(move |this, _| Ok((read_text(this, property)? == text).into()));
    register_method(REMOTE_WORK, name, is_equal);
}

fn methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getUser", "user"),
        ("getType", "type"),
        ("getDate", "date"),
        ("isHalfDay", "halfDay"),
        ("getComment", "comment"),
        ("getStatus", "status"),
        ("getEnd", "end"),
    ] {
        getter(REMOTE_WORK, name, property);
    }
    for (name, property) in [
        ("setUser", "user"),
        ("setHalfDay", "halfDay"),
        ("setEnd", "end"),
    ] {
        setter(REMOTE_WORK, name, property);
    }
    for (name, property, text) in [
        ("isHomeoffice", "type", HOME_OFFICE),
        ("isBusinessTrip", "type", BUSINESS_TRIP),
        ("isNew", "status", NEW),
        ("isApproved", "status", APPROVED),
        ("isRejected", "status", REJECTED),
    ] {
        compare(name, property, text);
    }
    let new_date = void_method(|this, call| set_date(this, date_of(&call.argument(0))));
    register_method(REMOTE_WORK, "setDate", new_date);
    let new_comment = void_method(|this, call| {
        let comment = call.argument(0);
        let comment = if comment.is_null() {
            "".into()
        } else {
            comment
        };
        write(this, "comment", comment)
    });
    register_method(REMOTE_WORK, "setComment", new_comment);
}

fn rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(rules::constraint())?;
    for property in ["user", "type", "date", "halfDay", "status", "createdDate"] {
        let is_set = Arc::new(NotNull::default_constraint());
        metadata.add_property_constraint(property, is_set)?;
    }
    let kinds = [HOME_OFFICE, BUSINESS_TRIP].map(Value::from);
    let known = Choice::new(ChoiceOptions {
        choices: Some(PhpArray::list(kinds)),
        ..ChoiceOptions::default()
    });
    metadata.add_property_constraint("type", Arc::new(known))?;
    let length = Length::new(LengthOptions {
        max: Some(COMMENT_LENGTH),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint("comment", Arc::new(length))?;
    Ok(())
}

/// `new RemoteWork($createdBy, $createdDate)`.
pub(crate) fn new_entry(author: &Object, now: DateTimeImmutable) -> Result<Object, Thrown> {
    let work = construct(REMOTE_WORK, &[])?;
    write(&work, "createdBy", Value::Object(author.clone()))?;
    write(&work, "createdDate", Value::new_object(now))?;
    Ok(work)
}

/// `clone $work` for another day.
pub(crate) fn copy_for(work: &Object, day: DateTimeImmutable) -> Result<Object, Thrown> {
    let copy = construct(REMOTE_WORK, &[])?;
    for property in [
        "user",
        "type",
        "halfDay",
        "comment",
        "status",
        "createdBy",
        "createdDate",
    ] {
        write(&copy, property, read(work, property)?)?;
    }
    set_date(&copy, Some(day))?;
    Ok(copy)
}

/// `approve($user, $dateTime)`.
pub(crate) fn approve(work: &Object, user: &Object, now: DateTimeImmutable) -> Result<(), Thrown> {
    write(work, "approvedBy", Value::Object(user.clone()))?;
    write(work, "approvedDate", Value::new_object(now))?;
    write(work, "status", APPROVED.into())
}

/// `reject()`.
pub(crate) fn reject(work: &Object) -> Result<(), Thrown> {
    write(work, "approvedBy", Value::Null)?;
    write(work, "approvedDate", Value::Null)?;
    write(work, "status", REJECTED.into())
}
