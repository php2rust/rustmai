//! `Entity/GoogleCalendarLink.php` and its repository: which event or task
//! made which record.
//!
//! When the record is deleted, its link stays, and a new record gets it.

use std::collections::HashMap;

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read_text, write};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::methods::getter;
use kimai_rs::plugin::EntityClass;
use kimai_rs::repository::objects;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use crate::account::ACCOUNT;

/// `GoogleCalendarLink::class`.
const LINK: &str = "KimaiPlugin\\GoogleCalendarBundle\\Entity\\GoogleCalendarLink";
const LONGEST_TEXT: i64 = 255;
/// The links that the page shows.
const LATEST: i64 = 25;

pub(crate) const ENTITY: EntityClass = EntityClass {
    class: LINK,
    mapping,
    methods,
    rules,
};

fn mapping() {
    let created = column("created_at", "datetime_immutable");
    let properties = vec![
        Property::id(),
        Property::many_to_one("account", ACCOUNT, None, join_column(false, "CASCADE")),
        Property::many_to_one("timesheet", TIMESHEET, None, join_column(true, "SET NULL")),
        Property::text("sourceType", "source_type", 10, false),
        Property::text("sourceId", "source_id", LONGEST_TEXT, false),
        Property::text("title", "title", LONGEST_TEXT, true),
        Property::nullable("createdAt", "DateTimeImmutable", vec![created.into()]),
    ];
    let attributes = class_attributes(LINK, "kimai2_google_calendar_links");
    declare(LINK, attributes, properties);
}

fn methods() {
    for (name, property) in [
        ("getTimesheet", "timesheet"),
        ("getSourceType", "sourceType"),
        ("getTitle", "title"),
    ] {
        getter(LINK, name, property);
    }
}

/// The class has no rules.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is that of `EntityClass`"
)]
const fn rules(_: &mut ClassMetadata) -> Result<(), Error> {
    Ok(())
}

/// The links of an account, with their records.
fn of_account(database: &RequestDatabase, account: &Object) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["l".into()])?
        .from(LINK, "l", None)?
        .left_join("l.timesheet", "t", None, None, None)?
        .add_select(vec!["t".into()])?
        .and_where(vec!["l.account = :account".into()])?
        .set_parameter("account", Value::Object(account.clone()), None);
    Ok(builder)
}

/// The name of an event or a task in all sources, such as `task:1`.
pub(crate) fn key(kind: &str, id: &str) -> String {
    format!("{kind}:{id}")
}

/// `findByKeys($account, $keys)` for the ids of the sources.
pub(crate) fn find(
    database: &RequestDatabase,
    account: &Object,
    ids: Vec<Value>,
) -> Result<HashMap<String, Object>, Thrown> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut builder = of_account(database, account)?;
    builder
        .and_where(vec!["l.sourceId IN (:ids)".into()])?
        .set_parameter("ids", PhpArray::list(ids), None);
    let links = objects(&builder)?.into_iter().map(|link| {
        let key = key(
            &read_text(&link, "sourceType")?,
            &read_text(&link, "sourceId")?,
        );
        Ok((key, link))
    });
    links.collect()
}

/// `findLatest($account)`.
pub(crate) fn latest(database: &RequestDatabase, account: &Object) -> Result<PhpArray, Thrown> {
    let mut builder = of_account(database, account)?;
    builder
        .order_by("l.createdAt", Some("DESC".into()))?
        .set_max_results(Some(LATEST))?;
    Ok(PhpArray::list(
        objects(&builder)?.into_iter().map(Value::Object),
    ))
}

/// `new GoogleCalendarLink($account, $sourceType, $sourceId)`.
pub(crate) fn new(account: &Object, kind: &str, id: &str) -> Result<Object, Thrown> {
    let link = construct(LINK, &[])?;
    write(&link, "account", Value::Object(account.clone()))?;
    write(&link, "sourceType", kind.into())?;
    write(&link, "sourceId", id.into())?;
    write(&link, "createdAt", Value::new_object(utc_date("now")?))?;
    Ok(link)
}

/// `setTimesheet($timesheet)` and `setTitle($title)`.
pub(crate) fn set(link: &Object, record: Value, title: &str) -> Result<(), Thrown> {
    let longest = usize::try_from(LONGEST_TEXT).unwrap_or_default();
    let title: String = title.chars().take(longest).collect();
    write(link, "timesheet", record)?;
    write(link, "title", title.into())
}
