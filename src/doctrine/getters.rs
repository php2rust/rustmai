//! The getters of the entities that the templates and the voters call.

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{
    Object, PhpArray, PhpObject as _, Thrown, Value, datetime,
};
use php2rs_doctrine_orm::object::{method, register_method};

use super::entity::{read, read_text, text, write};
use super::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, TEAM, TEAM_MEMBER, TIMESHEET, USER};
use crate::timesheet::record::{Timesheet, elements};
use crate::user::User;
use crate::{color, user};

/// The getters that only give the value of a property.
const PLAIN: [(&str, &[(&str, &str)]); 8] = [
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
            ("getBillableMode", "billableMode"),
            ("getMetaFields", "meta"),
        ],
    ),
    (
        PROJECT,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getCustomer", "customer"),
            ("getComment", "comment"),
            ("getNumber", "number"),
            ("getOrderNumber", "orderNumber"),
            ("getLockedUntil", "lockedUntil"),
            ("getInvoiceText", "invoiceText"),
            ("getMetaFields", "meta"),
            ("getBudgetType", "budgetType"),
            ("getBudget", "budget"),
            ("getTimeBudget", "timeBudget"),
            ("isGlobalActivities", "globalActivities"),
            ("isBillable", "billable"),
            ("isVisible", "visible"),
            ("getTeams", "teams"),
        ],
    ),
    (
        CUSTOMER,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getNumber", "number"),
            ("getComment", "comment"),
            ("getCompany", "company"),
            ("getVatId", "vatId"),
            ("getContact", "contact"),
            ("getAddress", "address"),
            ("getAddressLine1", "addressLine1"),
            ("getAddressLine2", "addressLine2"),
            ("getAddressLine3", "addressLine3"),
            ("getPostCode", "postCode"),
            ("getCity", "city"),
            ("getCountry", "country"),
            ("getLanguage", "language"),
            ("getCurrency", "currency"),
            ("getPhone", "phone"),
            ("getFax", "fax"),
            ("getMobile", "mobile"),
            ("getEmail", "email"),
            ("getHomepage", "homepage"),
            ("getTimezone", "timezone"),
            ("getInvoiceEmail", "invoiceEmail"),
            ("getInvoiceTemplate", "invoiceTemplate"),
            ("getInvoiceText", "invoiceText"),
            ("getBuyerReference", "buyerReference"),
            ("getMetaFields", "meta"),
            ("getBudgetType", "budgetType"),
            ("getBudget", "budget"),
            ("getTimeBudget", "timeBudget"),
            ("isBillable", "billable"),
            ("isVisible", "visible"),
            ("getTeams", "teams"),
        ],
    ),
    (
        ACTIVITY,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getProject", "project"),
            ("getComment", "comment"),
            ("getNumber", "number"),
            ("getInvoiceText", "invoiceText"),
            ("getMetaFields", "meta"),
            ("getBudgetType", "budgetType"),
            ("getBudget", "budget"),
            ("getTimeBudget", "timeBudget"),
            ("isBillable", "billable"),
            ("isVisible", "visible"),
            ("getTeams", "teams"),
        ],
    ),
    (
        TAG,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("isVisible", "visible"),
        ],
    ),
    (
        TEAM,
        &[
            ("getId", "id"),
            ("getName", "name"),
            ("getMembers", "members"),
            ("getCustomers", "customers"),
            ("getProjects", "projects"),
            ("getActivities", "activities"),
        ],
    ),
    (
        TEAM_MEMBER,
        &[
            ("getUser", "user"),
            ("getTeam", "team"),
            ("isTeamlead", "teamlead"),
        ],
    ),
    (
        USER,
        &[
            ("getId", "id"),
            ("getUserIdentifier", "username"),
            ("getUsername", "username"),
            ("getAlias", "alias"),
            ("getTitle", "title"),
            ("getAvatar", "avatar"),
            ("getAccountNumber", "accountNumber"),
            ("getEmail", "email"),
            ("getRegisteredAt", "registeredAt"),
            ("getSupervisor", "supervisor"),
            ("isEnabled", "enabled"),
            ("isSystemAccount", "systemAccount"),
        ],
    ),
];

/// Gives a stored date the time zone of its entity.
pub(crate) fn change_zone(date: &Object, zone: &DateTimeZone) {
    // Doctrine and the forms make different objects for a `\\DateTime`.
    if let Some(date) = date.downcast_ref::<DateTime>() {
        date.set_timezone(zone);
    } else if let Some(date) = date.downcast_ref::<datetime::DateTime>() {
        date.set_timezone(zone.clone().into());
    }
}

/// `localizeDates()`: the dates are in UTC in the database. They get the time
/// zone of the entity when the first of them is read. An entity without a
/// time zone gets that of the user.
fn localize_dates(entity: &Object, properties: &[&str]) -> Result<(), Thrown> {
    if read(entity, "localized")?.is_truthy() {
        return Ok(());
    }
    if read(entity, "timezone")?.is_null() {
        let name = date_default_timezone_get().get_name();
        write(entity, "timezone", Value::from(name))?;
    }
    for property in properties {
        let date = read(entity, property)?;
        let Some(date) = date.as_object() else {
            continue;
        };
        let zone = DateTimeZone::new(&read_text(entity, "timezone")?);
        let zone = zone.map_err(|error| thrown(&error))?;
        change_zone(date, &zone);
    }
    write(entity, "localized", Value::Bool(true))
}

/// A date of a project, in the time zone of the project.
///
/// # Errors
///
/// The object is no project, or its time zone does not exist.
pub fn project_date(project: &Object, property: &str) -> Result<Value, Thrown> {
    localize_dates(project, &["orderDate", "start", "end"])?;
    read(project, property)
}

/// A date of a timesheet record, in the time zone of the record.
///
/// # Errors
///
/// The object is no timesheet record, or its time zone does not exist.
pub fn local_date(record: &Object, property: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    localize_dates(record, &["begin", "end"])?;
    Ok(date_of(&read(record, property)?))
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

/// `isMonthlyBudget()` of an entity with a budget.
///
/// # Errors
///
/// The object has no budget, or the database does not answer.
pub fn is_monthly_budget(entity: &Object) -> Result<bool, Thrown> {
    let has_budget = to_float(&read(entity, "budget")?) > 0.0;
    let has_budget = has_budget || to_float(&read(entity, "timeBudget")?) > 0.0;
    Ok(has_budget && read_text(entity, "budgetType")? == "month")
}

/// `getVisibleMetaFields()`.
pub(crate) fn visible_meta_fields(entity: &Object) -> Result<Value, Thrown> {
    let mut visible = Vec::new();
    for field in elements(&read(entity, "meta")?)? {
        if read(&field, "visible")?.is_truthy() {
            visible.push(Value::Object(field));
        }
    }
    Ok(Value::Array(PhpArray::list(visible)))
}

/// `getLastLogin()`, in the time zone of the user.
///
/// # Errors
///
/// The object is no user, or the time zone does not exist.
pub fn last_login(entity: &Object, _: &str) -> Result<Value, Thrown> {
    let date = read(entity, "lastLogin")?;
    if let Value::Object(date) = &date {
        let zone = DateTimeZone::new(&user::timezone_of(entity)?);
        change_zone(date, &zone.map_err(|error| thrown(&error))?);
    }
    Ok(date)
}

/// `getWorkHoursMonday()` and so on: the names and the preferences.
const WORK_HOURS: [(&str, &str); 7] = [
    ("getWorkHoursMonday", "work_monday"),
    ("getWorkHoursTuesday", "work_tuesday"),
    ("getWorkHoursWednesday", "work_wednesday"),
    ("getWorkHoursThursday", "work_thursday"),
    ("getWorkHoursFriday", "work_friday"),
    ("getWorkHoursSaturday", "work_saturday"),
    ("getWorkHoursSunday", "work_sunday"),
];

/// The methods that only need the preferences and the roles of a user, so the
/// signed-in user has the same ones.
const SHARED: [&str; 8] = [
    "getFirstDayOfWeek",
    "getLocale",
    "getPreferenceValue",
    "getSkin",
    "isAdmin",
    "isExportDecimal",
    "isFirstDayOfWeekSunday",
    "isSuperAdmin",
];

/// Declares the getters of a user that are more than a property.
fn register_user() {
    for name in SHARED {
        let shared = method(move |this, call| {
            let user = User::from_entity(this)?;
            let result = user.call_method(name, call.arguments);
            result.unwrap_or(Ok(Value::Null))
        });
        register_method(USER, name, shared);
    }
    let display_name = method(|this, _| user::display_name_of(this).map(Value::from));
    register_method(USER, "getDisplayName", display_name);
    let initials = method(|this, _| {
        let name = user::display_name_of(this)?;
        user::initials(&name).map(Value::from)
    });
    register_method(USER, "getInitials", initials);
    let has_role = method(|this, call| {
        let role = text(&call.argument(0)).unwrap_or_default();
        user::has_role(this, &role.to_ascii_uppercase()).map(Value::Bool)
    });
    register_method(USER, "hasRole", has_role);
    let roles = method(|this, _| {
        let roles = user::roles_of(this)?.into_iter().map(Value::from);
        Ok(Value::Array(PhpArray::list(roles)))
    });
    register_method(USER, "getRoles", roles);
    let last_login = method(|this, _| last_login(this, ""));
    register_method(USER, "getLastLogin", last_login);
    let timezone = method(|this, _| user::timezone_of(this).map(Value::from));
    register_method(USER, "getTimezone", timezone);
    let language = method(|this, _| user::language_of(this).map(Value::from));
    register_method(USER, "getLanguage", language);
    for (name, preference) in WORK_HOURS {
        let seconds = method(move |this, _| {
            let seconds = user::preference_of(this, preference)?.map(Value::from);
            Ok(Value::Int(seconds.as_ref().map_or(0, to_int)))
        });
        register_method(USER, name, seconds);
    }
    let teams = method(|this, _| {
        let teams = user::teams_of(this)?.into_iter().map(Value::Object);
        Ok(Value::Array(PhpArray::list(teams)))
    });
    register_method(USER, "getTeams", teams);
}

/// Declares the getters, one time for the process.
pub fn register() {
    for (class, getters) in PLAIN {
        for &(name, property) in getters {
            register_method(class, name, method(move |this, _| read(this, property)));
        }
    }
    // The default color is the same as no color.
    for class in [PROJECT, CUSTOMER, ACTIVITY, TAG, TEAM, USER] {
        let getter = method(|this, _| {
            let color = read_text(this, "color")?;
            let is_set = !color.is_empty() && color != color::DEFAULT;
            Ok(if is_set { color.into() } else { Value::Null })
        });
        register_method(class, "getColor", getter);
    }
    for class in [CUSTOMER, PROJECT, ACTIVITY] {
        for (name, property) in [("hasBudget", "budget"), ("hasTimeBudget", "timeBudget")] {
            let getter = method(move |this, _| {
                let budget = to_float(&read(this, property)?);
                Ok(Value::Bool(budget > 0.0))
            });
            register_method(class, name, getter);
        }
        let is_monthly = method(|this, _| is_monthly_budget(this).map(Value::Bool));
        register_method(class, "isMonthlyBudget", is_monthly);
        let meta_fields = method(|this, _| visible_meta_fields(this));
        register_method(class, "getVisibleMetaFields", meta_fields);
    }
    for (name, property) in [
        ("getOrderDate", "orderDate"),
        ("getStart", "start"),
        ("getEnd", "end"),
    ] {
        let date = method(move |this, _| project_date(this, property));
        register_method(PROJECT, name, date);
    }
    let is_global = method(|this, _| Ok(Value::Bool(read(this, "project")?.is_null())));
    register_method(ACTIVITY, "isGlobal", is_global);
    register_user();
    for (name, property) in [("getBegin", "begin"), ("getEnd", "end")] {
        let date = move |this: &Object| -> Result<Value, Thrown> {
            Ok(local_date(this, property)?.map_or(Value::Null, DateTime::object))
        };
        register_method(TIMESHEET, name, method(move |this, _| date(this)));
    }
    let kind = method(|_, _| Ok(Value::from("timesheet")));
    register_method(TIMESHEET, "getType", kind);
    let tags = method(|this, _| {
        let names = Timesheet::from_object(this.clone()).tag_names()?;
        Ok(PhpArray::list(names.into_iter().map(Value::from)).into())
    });
    register_method(TIMESHEET, "getTagsAsArray", tags);
    register_method(TIMESHEET, "getDuration", method(|this, _| duration(this)));
    let pause = method(|this, _| match read(this, "break")? {
        Value::Null => Ok(Value::Int(0)),
        seconds => Ok(seconds),
    });
    register_method(TIMESHEET, "getBreak", pause);
}
