//! `Entity/SharedProjectTimesheet.php`.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, read_text, related, write};
use kimai_rs::doctrine::mapping::property::{Property, class_attributes, declare, join_column};
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT};
use kimai_rs::doctrine::methods::{argument_error, getter, setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::{method, register_method, void_method};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use crate::time_record::MergeMode;

/// `SharedProjectTimesheet::class`.
pub(crate) const PORTAL: &str = "KimaiPlugin\\CustomerPortalBundle\\Entity\\SharedProjectTimesheet";

/// What the portal shows, if the switch is on.
const SWITCHES: [(&str, &str, [&str; 2]); 6] = [
    (
        "entryUserVisible",
        "entry_user_visible",
        ["isEntryUserVisible", "setEntryUserVisible"],
    ),
    (
        "entryRateVisible",
        "entry_rate_visible",
        ["isEntryRateVisible", "setEntryRateVisible"],
    ),
    (
        "annualChartVisible",
        "annual_chart_visible",
        ["isAnnualChartVisible", "setAnnualChartVisible"],
    ),
    (
        "monthlyChartVisible",
        "monthly_chart_visible",
        ["isMonthlyChartVisible", "setMonthlyChartVisible"],
    ),
    (
        "budgetStatsVisible",
        "budget_stats_visible",
        ["isBudgetStatsVisible", "setBudgetStatsVisible"],
    ),
    (
        "timeBudgetStatsVisible",
        "time_budget_stats_visible",
        ["isTimeBudgetStatsVisible", "setTimeBudgetStatsVisible"],
    ),
];

pub(crate) static ENTITIES: [EntityClass; 1] = [EntityClass {
    class: PORTAL,
    mapping: map,
    methods,
    rules,
}];

fn map() {
    let owner =
        |name, class| Property::many_to_one(name, class, None, join_column(true, "CASCADE"));
    let mut properties = vec![
        Property::id(),
        owner("customer", CUSTOMER),
        owner("project", PROJECT),
        Property::text("shareKey", "share_key", 20, true),
        Property::text("password", "password", 255, true),
        Property::text("recordMergeMode", "record_merge_mode", 50, false)
            .starts_with(MergeMode::None.value().into()),
    ];
    let switches = SWITCHES.iter();
    properties.extend(switches.map(|(name, column, _)| Property::flag(name, column, false)));
    let attributes = class_attributes(PORTAL, "kimai2_customer_portals");
    declare(PORTAL, attributes, properties);
}

/// `hasPassword()`.
pub(crate) fn has_password(portal: &Object) -> Result<bool, Thrown> {
    Ok(!read_text(portal, "password")?.is_empty())
}

fn methods() {
    for (get, set, property) in [
        ("getShareKey", "setShareKey", "shareKey"),
        ("getPassword", "setPassword", "password"),
        (
            "getRecordMergeMode",
            "setRecordMergeMode",
            "recordMergeMode",
        ),
    ] {
        getter(PORTAL, get, property);
        setter(PORTAL, set, property);
    }
    for (get, set, property, class) in [
        ("getCustomer", "setCustomer", "customer", CUSTOMER),
        ("getProject", "setProject", "project", PROJECT),
    ] {
        getter(PORTAL, get, property);
        let set_owner = void_method(move |this, call| match call.argument(0) {
            Value::Null => Err(argument_error(PORTAL, set, property, class, "null")),
            owner => write(this, property, owner),
        });
        register_method(PORTAL, set, set_owner);
    }
    for (property, _, [get, set]) in SWITCHES {
        getter(PORTAL, get, property);
        setter(PORTAL, set, property);
    }
    getter(PORTAL, "getId", "id");
    let has = method(|this, _| Ok(has_password(this)?.into()));
    register_method(PORTAL, "hasPassword", has);
    let merges = method(|this, _| {
        let mode = read_text(this, "recordMergeMode")?;
        Ok(Value::Bool(mode != MergeMode::None.value()))
    });
    register_method(PORTAL, "hasRecordMerging", merges);
    let kind = method(|this, _| {
        let has_customer = related(this, "customer")?.is_some();
        Ok(if has_customer { "customer" } else { "project" }.into())
    });
    register_method(PORTAL, "getType", kind);
}

fn rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("shareKey")))?;
    for (property, max) in [("shareKey", 20), ("password", 255), ("recordMergeMode", 50)] {
        let length = Length::new(LengthOptions {
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    Ok(())
}

/// If the portal shows this part.
pub(crate) fn shows(portal: &Object, switch: &str) -> Result<bool, Thrown> {
    Ok(matches!(read(portal, switch)?, Value::Bool(true)))
}
