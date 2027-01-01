//! The entities as the serializer writes them: the `#[Serializer\...]`
//! attributes of `src/Entity/*.php`, for the groups that the ported routes of
//! `src/API/*.php` use. The names are in the order of the
//! serializer, which writes the virtual properties first.

use php2rs_compatibility_tools::date::DateTimeZone;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};

use crate::color;
use crate::doctrine::entity::{id_of, items, read, read_text, related, text};
use crate::doctrine::mapping::{CUSTOMER, USER};
use crate::invoice::entity::{created_at, is_overdue};
use crate::plugin::plugins;
use crate::timesheet::record::{Timesheet, elements};
use crate::user::{User, initials};

/// `DATE_ISO8601`, the format of a time.
const TIME: &str = "Y-m-d\\TH:i:sO";
/// The format of a day.
const DAY: &str = "Y-m-d";

/// The rates of a record that an answer has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rates {
    /// The user has no permission `view_rate` for the record.
    Hidden,
    /// The group `Timesheet_Rate`.
    Totals,
    /// The groups `Timesheet_Rate` and `Timesheet_Entity_Rate`.
    All,
}

/// Adds properties with their values as they are.
pub(super) fn add(fields: &mut PhpArray, entity: &Object, names: &[&str]) -> Result<(), Thrown> {
    for name in names {
        fields.insert(*name, read(entity, name)?);
    }
    Ok(())
}

/// `getColorSafe()`: the color of the entity, or one that comes from the name.
///
/// # Errors
///
/// What the database reports.
pub fn safe_color(entity: &Object, name: &str) -> Result<Value, Thrown> {
    let color = text(&read(entity, "color")?).filter(|color| color != color::DEFAULT);
    Ok(color.map_or_else(|| color::for_text(name).into(), Value::from))
}

/// `getVisibleMetaFields()`: the names and the values of the own fields that
/// the API shows.
pub(super) fn meta_fields(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = Vec::new();
    for meta in elements(&read(entity, "meta")?)? {
        if read(&meta, "visible")?.is_truthy() {
            let mut field = PhpArray::new();
            add(&mut field, &meta, &["name", "value"])?;
            fields.push(Value::Array(field));
        }
    }
    Ok(Value::Array(PhpArray::list(fields)))
}

/// An entity in the group `Expanded`, or `null`.
pub(super) fn expanded(
    entity: Option<Object>,
    write: fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| write(&entity).map(Value::Array))
}

/// The id of an entity in the group `Not_Expanded`, or `null`.
pub(super) fn reference(entity: Option<&Object>) -> Result<Value, Thrown> {
    let id = entity.map(id_of).transpose()?.flatten();
    Ok(id.map_or(Value::Null, Value::Int))
}

/// `Customer` as a part of another entity.
fn customer(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    let names = [
        "id", "name", "number", "comment", "visible", "billable", "company", "country", "language",
        "currency", "phone", "fax", "mobile", "homepage", "timezone",
    ];
    add(&mut fields, entity, &names)?;
    fields.insert("metaFields", meta_fields(entity)?);
    add(&mut fields, entity, &["color"])?;
    Ok(fields)
}

/// A day of a project, in the time zone of the project.
fn project_day(entity: &Object, property: &str) -> Result<Value, Thrown> {
    let Some(date) = date_of(&read(entity, property)?) else {
        return Ok(Value::Null);
    };
    let day = match text(&read(entity, "timezone")?) {
        Some(zone) => {
            let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
            date.set_timezone(&zone).format(DAY)
        }
        None => date.format(DAY),
    };
    Ok(Value::from(day))
}

/// The properties of a project from the name to the own fields.
pub(super) fn add_project(fields: &mut PhpArray, entity: &Object) -> Result<(), Thrown> {
    add(fields, entity, &["name", "orderNumber"])?;
    for name in ["orderDate", "start", "end"] {
        fields.insert(name, project_day(entity, name)?);
    }
    let locked_until = date_of(&read(entity, "lockedUntil")?);
    let locked_until = locked_until.map(|date| date.format(DAY));
    fields.insert("lockedUntil", locked_until.map_or(Value::Null, Value::from));
    add(fields, entity, &["comment", "visible", "billable"])?;
    fields.insert("metaFields", meta_fields(entity)?);
    Ok(())
}

/// `Project`.
fn project(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id"])?;
    let owner = expanded(related(entity, "customer")?, customer)?;
    fields.insert("customer", owner);
    add_project(&mut fields, entity)?;
    let names = ["globalActivities", "number", "color"];
    add(&mut fields, entity, &names)?;
    Ok(fields)
}

/// `Team` in a list or as a part of another entity.
pub fn team(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id", "name", "color"])?;
    Ok(Value::Array(fields))
}

/// `Team`, for the groups `GROUPS_ENTITY` of the controller for teams.
///
/// # Errors
///
/// What the database reports.
pub fn one_team(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id", "name"])?;
    fields.insert("members", each(entity, "members", member)?);
    fields.insert("customers", each(entity, "customers", customer)?);
    fields.insert("projects", each(entity, "projects", project_of_team)?);
    fields.insert("activities", each(entity, "activities", activity_of_team)?);
    add(&mut fields, entity, &["color"])?;
    Ok(Value::Array(fields))
}

/// The entities of a collection.
fn each(
    entity: &Object,
    collection: &str,
    write: impl Fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<Value, Thrown> {
    let entities = items(entity, collection)?;
    let entities = entities
        .iter()
        .map(|entity| write(entity).map(Value::Array));
    let entities: Vec<_> = entities.collect::<Result<_, _>>()?;
    Ok(Value::Array(PhpArray::list(entities)))
}

/// `TeamMember` as a part of a team.
fn member(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    fields.insert("user", expanded(related(entity, "user")?, user)?);
    add(&mut fields, entity, &["teamlead"])?;
    Ok(fields)
}

/// `Project` as a part of a team, with the id of the customer.
fn project_of_team(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let owner = related(entity, "customer")?;
    fields.insert("customer", reference(owner.as_ref())?);
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id"])?;
    add_project(&mut fields, entity)?;
    let names = ["globalActivities", "number", "color"];
    add(&mut fields, entity, &names)?;
    Ok(fields)
}

/// `Activity` as a part of a team, with the id of the project.
fn activity_of_team(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let owner = related(entity, "project")?;
    fields.insert("project", reference(owner.as_ref())?);
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id"])?;
    add_activity(&mut fields, entity)?;
    add(&mut fields, entity, &["number", "color"])?;
    Ok(fields)
}

/// The properties of an activity from the name to the own fields.
pub(super) fn add_activity(fields: &mut PhpArray, entity: &Object) -> Result<(), Thrown> {
    let names = ["name", "comment", "visible", "billable"];
    add(fields, entity, &names)?;
    fields.insert("metaFields", meta_fields(entity)?);
    Ok(())
}

/// `Activity`.
fn activity(entity: &Object) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id"])?;
    let owner = expanded(related(entity, "project")?, project)?;
    fields.insert("project", owner);
    add_activity(&mut fields, entity)?;
    add(&mut fields, entity, &["number", "color"])?;
    Ok(fields)
}

/// `serializer.pre_serialize` for the plugins.
pub(super) fn before(entity: &Object) -> Result<(), Thrown> {
    let mut plugins = plugins().iter();
    plugins.try_for_each(|plugin| plugin.before_api_answer(entity))
}

/// `serializer.post_serialize` for the plugins.
pub(super) fn finished(entity: &Object, mut fields: PhpArray) -> Result<PhpArray, Thrown> {
    for plugin in plugins() {
        plugin.change_api_answer(entity, &mut fields)?;
    }
    Ok(fields)
}

/// The values of a part of an entity of a plugin, or `null`.
///
/// # Errors
///
/// What the database reports.
pub fn part(entity: Option<Object>) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| {
        let fields = match entity.class() {
            USER => user(&entity),
            CUSTOMER => customer(&entity),
            _ => {
                let mut fields = project(&entity)?;
                // The serializer writes a customer only for a request that
                // wants all parts.
                fields.remove(&Key::from("customer"));
                Ok(fields)
            }
        };
        fields.map(Value::Array)
    })
}

/// `User`.
pub(super) fn user(entity: &Object) -> Result<PhpArray, Thrown> {
    let user = User::from_entity(entity)?;
    let name = user.display_name();
    let has_token = !read(entity, "apiToken")?.is_null();
    let mut fields = PhpArray::new();
    fields.insert("apiToken", Value::Bool(has_token));
    fields.insert("locale", Value::from(user.locale()));
    fields.insert("timezone", Value::from(user.timezone()));
    fields.insert("language", Value::from(user.language()));
    fields.insert("initials", Value::from(initials(name)?));
    fields.insert("color-safe", safe_color(entity, name)?);
    let names = [
        "id",
        "alias",
        "title",
        "avatar",
        "username",
        "email",
        "accountNumber",
        "enabled",
        "systemAccount",
        "color",
    ];
    add(&mut fields, entity, &names)?;
    Ok(fields)
}

/// A comment on a customer, a project or an activity.
///
/// # Errors
///
/// What the database reports.
pub fn comment(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    add(&mut fields, entity, &["id", "message"])?;
    let author = expanded(related(entity, "createdBy")?, user)?;
    fields.insert("createdBy", author);
    let time = date_of(&read(entity, "createdAt")?).map(|time| time.format(TIME));
    fields.insert("createdAt", time.map_or(Value::Null, Value::from));
    add(&mut fields, entity, &["pinned"])?;
    Ok(Value::Array(fields))
}

/// `Invoice`. The answer for a list and that for one invoice are the same.
///
/// # Errors
///
/// What the database reports.
pub fn invoice(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let time = created_at(entity)?.map(|time| time.format(TIME));
    fields.insert("createdAt", time.map_or(Value::Null, Value::from));
    fields.insert("overdue", is_overdue(entity)?.into());
    add(&mut fields, entity, &["id", "invoiceNumber", "comment"])?;
    let owner = expanded(related(entity, "customer")?, customer)?;
    fields.insert("customer", owner);
    fields.insert("user", expanded(related(entity, "user")?, user)?);
    let names = [
        "total",
        "tax",
        "currency",
        "dueDays",
        "vat",
        "status",
        "invoiceFilename",
    ];
    add(&mut fields, entity, &names)?;
    let day = date_of(&read(entity, "paymentDate")?).map(|day| day.format(DAY));
    fields.insert("paymentDate", day.map_or(Value::Null, Value::from));
    fields.insert("metaFields", meta_fields(entity)?);
    Ok(Value::Array(fields))
}

/// The names of the tags.
fn tags(record: &Timesheet) -> Result<Value, Thrown> {
    let tags = record.tags()?;
    let names: Result<Vec<_>, _> = tags.iter().map(|tag| read_text(tag, "name")).collect();
    Ok(Value::Array(PhpArray::list(
        names?.into_iter().map(Value::from),
    )))
}

/// The times of a record.
fn add_times(fields: &mut PhpArray, record: &Timesheet) -> Result<(), Thrown> {
    for (name, date) in [("begin", record.begin()?), ("end", record.end()?)] {
        let date = date.map(|date| date.format(TIME));
        fields.insert(name, date.map_or(Value::Null, Value::from));
    }
    // An old record can have no values.
    add(fields, record.object(), &["duration", "break"])
}

/// The part of a record that comes after its description.
fn add_state(fields: &mut PhpArray, record: &Timesheet, rates: Rates) -> Result<(), Thrown> {
    let names: &[&str] = match rates {
        Rates::Hidden => &[],
        Rates::Totals => &["rate", "internalRate"],
        Rates::All => &["rate", "internalRate", "fixedRate", "hourlyRate"],
    };
    add(fields, record.object(), names)?;
    add(fields, record.object(), &["exported", "billable"])?;
    fields.insert("metaFields", meta_fields(record.object())?);
    Ok(())
}

/// One record in the groups `GROUPS_ENTITY`: the other entities are ids.
///
/// # Errors
///
/// What the database reports.
pub fn timesheet(record: &Timesheet, rates: Rates) -> Result<Value, Thrown> {
    before(record.object())?;
    let mut fields = PhpArray::new();
    fields.insert("activity", reference(record.activity()?.as_ref())?);
    fields.insert("project", reference(record.project()?.as_ref())?);
    fields.insert("user", reference(record.user()?.as_ref())?);
    fields.insert("tags", tags(record)?);
    add(&mut fields, record.object(), &["id"])?;
    add_times(&mut fields, record)?;
    add(&mut fields, record.object(), &["description"])?;
    add_state(&mut fields, record, rates)?;
    finished(record.object(), fields).map(Value::Array)
}

/// A record of a list in the groups `GROUPS_COLLECTION_FULL`.
///
/// # Errors
///
/// What the database reports.
pub fn expanded_timesheet(record: &Timesheet, rates: Rates) -> Result<Value, Thrown> {
    before(record.object())?;
    let mut fields = PhpArray::new();
    fields.insert("tags", tags(record)?);
    add(&mut fields, record.object(), &["id"])?;
    add_times(&mut fields, record)?;
    fields.insert("user", expanded(record.user()?, user)?);
    fields.insert("activity", expanded(record.activity()?, activity)?);
    fields.insert("project", expanded(record.project()?, project)?);
    add(&mut fields, record.object(), &["description"])?;
    add_state(&mut fields, record, rates)?;
    finished(record.object(), fields).map(Value::Array)
}
