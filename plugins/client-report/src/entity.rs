//! `Entity/SharedReport.php`.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{change, items, read, read_text, related, write};
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, USER};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// `SharedReport::class`.
pub(crate) const REPORT: &str = "KimaiPlugin\\ClientReportBundle\\Entity\\SharedReport";

const IMMUTABLE: &str = "DateTimeImmutable";
const TOKEN_BYTES: i64 = 16;

/// The collections: the property, its class, the table with its column, and
/// the methods that change it.
const COLLECTIONS: [(&str, &str, [&str; 2], [&str; 3]); 4] = [
    (
        "users",
        USER,
        ["kimai2_shared_reports_users", "user_id"],
        ["getUsers", "addUser", "removeUser"],
    ),
    (
        "activities",
        ACTIVITY,
        ["kimai2_shared_reports_activities", "activity_id"],
        ["getActivities", "addActivity", "removeActivity"],
    ),
    (
        "tags",
        TAG,
        ["kimai2_shared_reports_tags", "tag_id"],
        ["getTags", "addTag", "removeTag"],
    ),
    (
        "excludedProjects",
        PROJECT,
        ["kimai2_shared_reports_excluded_projects", "project_id"],
        [
            "getExcludedProjects",
            "addExcludedProject",
            "removeExcludedProject",
        ],
    ),
];

pub(crate) static ENTITIES: [EntityClass; 1] = [EntityClass {
    class: REPORT,
    mapping: map,
    methods,
    rules,
}];

fn map() {
    let owner =
        |name, class| Property::many_to_one(name, class, None, join_column(true, "CASCADE"));
    let day = |name, column_name| {
        let column = column(column_name, "date_immutable");
        Property::nullable(name, IMMUTABLE, vec![column.into()])
    };
    let mut creator = join_column(true, "SET NULL");
    creator.name = Some("created_by".to_owned());
    let created = column("created_at", "datetime_immutable");
    let mut properties = vec![
        Property::id(),
        Property::text("token", "token", 64, false),
        Property::text("title", "title", 255, true),
        owner("customer", CUSTOMER),
        owner("project", PROJECT),
        day("dateStart", "date_start"),
        day("dateEnd", "date_end"),
        Property::flag("showNonBillable", "show_non_billable", true),
        Property::text("locale", "locale", 10, false).starts_with("en".into()),
        Property::many_to_one("createdBy", USER, None, creator),
        Property::nullable("createdAt", IMMUTABLE, vec![created.into()]),
        Property::optional("expiresAt", IMMUTABLE, "expires_at", "date_immutable"),
        Property::changed_at("revokedAt", "revoked_at"),
        Property::with_default("views", "int", 0.into(), column("views", "integer")),
        Property::changed_at("lastViewAt", "last_view_at"),
    ];
    let collections = COLLECTIONS.iter();
    properties.extend(collections.map(|(name, class, [table, column], _)| {
        Property::many_to_many(name, class, None, table, ["shared_report_id", column])
    }));
    declare(
        REPORT,
        class_attributes(REPORT, "kimai2_shared_reports"),
        properties,
    );
}

fn methods() {
    getter(REPORT, "getId", "id");
    getter(REPORT, "getToken", "token");
    getter(REPORT, "getViews", "views");
    getter(REPORT, "getLastViewAt", "lastViewAt");
    for (get, set, property) in [
        ("getTitle", "setTitle", "title"),
        ("getCustomer", "setCustomer", "customer"),
        ("getProject", "setProject", "project"),
        ("getDateStart", "setDateStart", "dateStart"),
        ("getDateEnd", "setDateEnd", "dateEnd"),
        ("isShowNonBillable", "setShowNonBillable", "showNonBillable"),
        ("getLocale", "setLocale", "locale"),
        ("getExpiresAt", "setExpiresAt", "expiresAt"),
    ] {
        getter(REPORT, get, property);
        setter(REPORT, set, property);
    }
    for (property, _, _, [get, add, remove]) in COLLECTIONS {
        getter(REPORT, get, property);
        for (name, adds) in [(add, true), (remove, false)] {
            let body = void_method(move |this, call| {
                if let Value::Object(item) = call.argument(0) {
                    change(this, property, &item, adds)?;
                }
                Ok(())
            });
            register_method(REPORT, name, body);
        }
    }
    for (name, is) in [
        ("isRevoked", is_revoked as fn(&Object) -> _),
        ("isExpired", is_expired),
        ("isAccessible", is_accessible),
    ] {
        register_method(
            REPORT,
            name,
            method(move |this, _| is(this).map(Value::Bool)),
        );
    }
    for (name, text) in [
        ("getScopeName", scope_name as fn(&Object) -> _),
        ("getCustomerName", customer_name),
    ] {
        let body = method(move |this, _| text(this).map(Value::from));
        register_method(REPORT, name, body);
    }
}

fn rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    for property in ["dateStart", "dateEnd"] {
        metadata.add_property_constraint(property, Arc::new(NotNull::default_constraint()))?;
    }
    Ok(())
}

/// `new SharedReport()`.
pub(crate) fn new_report() -> Result<Object, Thrown> {
    let report = construct(REPORT, &[])?;
    let token = random_bytes(TOKEN_BYTES)?;
    let token: Vec<_> = token.iter().map(|byte| format!("{byte:02x}")).collect();
    write(&report, "token", token.concat().into())?;
    set_date(&report, "createdAt", Some(DateTimeImmutable::now()))?;
    for (property, ..) in COLLECTIONS {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(&report, property, Value::Object(empty))?;
    }
    Ok(report)
}

/// The date in a property.
pub(crate) fn date(report: &Object, property: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(report, property)?))
}

pub(crate) fn set_date(
    report: &Object,
    property: &str,
    date: Option<DateTimeImmutable>,
) -> Result<(), Thrown> {
    write(
        report,
        property,
        date.map_or(Value::Null, Value::new_object),
    )
}

/// `isRevoked()`.
pub(crate) fn is_revoked(report: &Object) -> Result<bool, Thrown> {
    Ok(!read(report, "revokedAt")?.is_null())
}

/// `isExpired()`.
pub(crate) fn is_expired(report: &Object) -> Result<bool, Thrown> {
    let Some(end) = date(report, "expiresAt")? else {
        return Ok(false);
    };
    let today = DateTimeImmutable::new("today", None).map_err(|error| thrown(&error))?;
    Ok(end.get_timestamp() < today.get_timestamp())
}

/// `isAccessible()`.
pub(crate) fn is_accessible(report: &Object) -> Result<bool, Thrown> {
    Ok(!is_revoked(report)? && !is_expired(report)?)
}

/// `getScopeName()`: the project or the customer that the report is about.
pub(crate) fn scope_name(report: &Object) -> Result<String, Thrown> {
    for property in ["project", "customer"] {
        if let Some(scope) = related(report, property)? {
            return read_text(&scope, "name");
        }
    }
    Ok(String::new())
}

/// The customer of the report, or of its project.
pub(crate) fn customer_of(report: &Object) -> Result<Option<Object>, Thrown> {
    if let Some(project) = related(report, "project")?
        && let Some(customer) = related(&project, "customer")?
    {
        return Ok(Some(customer));
    }
    related(report, "customer")
}

/// `getCustomerName()`.
pub(crate) fn customer_name(report: &Object) -> Result<String, Thrown> {
    let customer = customer_of(report)?;
    let name = customer.map(|customer| read_text(&customer, "name"));
    Ok(name.transpose()?.unwrap_or_default())
}

/// The ids in a collection.
pub(crate) fn ids(report: &Object, property: &str) -> Result<Vec<i64>, Thrown> {
    let items = items(report, property)?;
    items.iter().map(kimai_rs::doctrine::entity::id).collect()
}
