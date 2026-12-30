//! The getters of the entities that the templates and the voters call.

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{method, register_method};

use super::entity::{read, read_text};
use super::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, TIMESHEET};
use crate::color;

/// The getters that only give the value of a property.
const PLAIN: [(&str, &[(&str, &str)]); 5] = [
    (
        TIMESHEET,
        &[
            ("getId", "id"),
            ("getUser", "user"),
            ("getProject", "project"),
            ("getActivity", "activity"),
            ("getDescription", "description"),
            ("getRate", "rate"),
            ("getInternalRate", "internalRate"),
            ("getFixedRate", "fixedRate"),
            ("getHourlyRate", "hourlyRate"),
            ("getTags", "tags"),
            ("getTimezone", "timezone"),
            ("isExported", "exported"),
            ("isBillable", "billable"),
            ("getBillable", "billable"),
        ],
    ),
    (
        PROJECT,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getCustomer", "customer"),
            ("isVisible", "visible"),
        ],
    ),
    (
        CUSTOMER,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getCurrency", "currency"),
            ("isVisible", "visible"),
        ],
    ),
    (
        ACTIVITY,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getProject", "project"),
            ("isVisible", "visible"),
        ],
    ),
    (TAG, &[("getId", "id"), ("getName", "name")]),
];

/// A date of a timesheet record, in the time zone of the record. The date is
/// in UTC in the database.
///
/// # Errors
///
/// The object is no timesheet record, or its time zone does not exist.
pub fn local_date(record: &Object, property: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(date) = date_of(&read(record, property)?) else {
        return Ok(None);
    };
    let zone =
        DateTimeZone::new(&read_text(record, "timezone")?).map_err(|error| thrown(&error))?;
    Ok(Some(date.set_timezone(&zone)))
}

/// `getDuration()`: the seconds, without the break.
fn duration(record: &Object) -> Result<Value, Thrown> {
    let stored = read(record, "duration")?;
    if !stored.is_null() {
        return Ok(stored);
    }
    let dates = (local_date(record, "begin")?, local_date(record, "end")?);
    let (Some(begin), Some(end)) = dates else {
        return Ok(Value::Null);
    };
    let pause = match read(record, "break")? {
        Value::Int(seconds) => seconds,
        _ => 0,
    };
    Ok(Value::Int(
        end.get_timestamp() - begin.get_timestamp() - pause,
    ))
}

/// Declares the getters, one time for the process.
pub fn register() {
    for (class, getters) in PLAIN {
        for &(name, property) in getters {
            register_method(class, name, method(move |this, _| read(this, property)));
        }
    }
    // The default color is the same as no color.
    for class in [PROJECT, CUSTOMER, ACTIVITY, TAG] {
        let getter = method(|this, _| {
            let color = read_text(this, "color")?;
            let is_set = !color.is_empty() && color != color::DEFAULT;
            Ok(if is_set { color.into() } else { Value::Null })
        });
        register_method(class, "getColor", getter);
    }
    for (name, property) in [("getBegin", "begin"), ("getEnd", "end")] {
        let date = move |this: &Object| -> Result<Value, Thrown> {
            Ok(local_date(this, property)?.map_or(Value::Null, DateTime::object))
        };
        register_method(TIMESHEET, name, method(move |this, _| date(this)));
    }
    register_method(TIMESHEET, "getDuration", method(|this, _| duration(this)));
    let pause = method(|this, _| match read(this, "break")? {
        Value::Null => Ok(Value::Int(0)),
        seconds => Ok(seconds),
    });
    register_method(TIMESHEET, "getBreak", pause);
}
