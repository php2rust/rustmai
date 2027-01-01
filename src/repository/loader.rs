//! `src/Repository/Loader/*.php`: loads what a list shows of its entities with
//! a few queries. Without them, each row needs its own queries.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::value::{Object, Thrown};
use php2rs_doctrine_orm::entity_manager::EntityManager;

use super::{find_by_ids, list, objects};
use crate::doctrine::entity::{id_of, related};
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, INVOICE, PROJECT, TEAM, TIMESHEET, USER};

/// The teams decide which rows a user has access to.
const TEAMS: [(&str, &str); 1] = [("entity.teams", "teams")];
/// The own fields.
const META: [(&str, &str); 1] = [("entity.meta", "meta")];

/// The ids of stored entities, each one time.
fn ids_of(entities: &[Object]) -> Result<Vec<i64>, Thrown> {
    let mut ids = entities
        .iter()
        .map(id_of)
        .filter_map(Result::transpose)
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// The entities that a property names, each one time. An entity that is not
/// loaded yet stays so.
fn all_related(entities: &[Object], property: &str) -> Result<Vec<Object>, Thrown> {
    let mut found = BTreeMap::new();
    for entity in entities {
        if let Some(other) = related(entity, property)?
            && let Some(id) = id_of(&other)?
        {
            found.entry(id).or_insert(other);
        }
    }
    Ok(found.into_values().collect())
}

/// Loads collections of all these entities with one query. `joins` has the
/// path and the alias of each collection.
fn load(
    manager: &EntityManager,
    class: &str,
    entities: &[Object],
    joins: &[(&str, &str)],
) -> Result<(), Thrown> {
    let ids = ids_of(entities)?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("entity.id", list(&ids))?;
    builder
        .select(vec!["PARTIAL entity.{id}".into()])?
        .from(class, "entity", None)?
        .and_where(vec![is_wanted.into()])?;
    for &(path, alias) in joins {
        builder
            .add_select(vec![alias.into()])?
            .left_join(path, alias, None, None, None)?;
    }
    objects(&builder).map(drop)
}

/// `TeamLoader`: the members of teams.
pub(super) fn teams(manager: &EntityManager, teams: &[Object]) -> Result<(), Thrown> {
    let joins = [("entity.members", "members"), ("members.user", "user")];
    load(manager, TEAM, teams, &joins)
}

/// The memberships of users, with their teams.
fn memberships(manager: &EntityManager, users: &[Object]) -> Result<(), Thrown> {
    let joins = [
        ("entity.memberships", "memberships"),
        ("memberships.team", "team"),
    ];
    load(manager, USER, users, &joins)
}

/// The preferences of users.
fn preferences(manager: &EntityManager, users: &[Object]) -> Result<(), Thrown> {
    let joins = [("entity.preferences", "preferences")];
    load(manager, USER, users, &joins)
}

/// `UserLoader`: the preferences and the teams of users.
pub(super) fn users(manager: &EntityManager, users: &[Object]) -> Result<(), Thrown> {
    preferences(manager, users)?;
    memberships(manager, users)
}

/// `CustomerLoader`: the own fields and the teams of customers.
pub(super) fn customers(manager: &EntityManager, customers: &[Object]) -> Result<(), Thrown> {
    load(manager, CUSTOMER, customers, &META)?;
    load(manager, CUSTOMER, customers, &TEAMS)
}

/// The teams of projects and of their customers, which must be loaded.
fn project_teams(manager: &EntityManager, projects: &[Object]) -> Result<(), Thrown> {
    load(manager, PROJECT, projects, &TEAMS)?;
    let customers = all_related(projects, "customer")?;
    load(manager, CUSTOMER, &customers, &TEAMS)
}

/// `ProjectLoader`: the own fields of projects, and the teams that have access
/// to them.
pub(super) fn projects(manager: &EntityManager, projects: &[Object]) -> Result<(), Thrown> {
    load(manager, PROJECT, projects, &META)?;
    project_teams(manager, projects)
}

/// `ActivityLoader`: the own fields of activities, and the teams that have
/// access to them.
pub(super) fn activities(manager: &EntityManager, activities: &[Object]) -> Result<(), Thrown> {
    load(manager, ACTIVITY, activities, &META)?;
    project_teams(manager, &all_related(activities, "project")?)?;
    load(manager, ACTIVITY, activities, &TEAMS)
}

/// The own fields of the customer, the project and the activity of records
/// (`TimesheetQueryHint`).
pub(super) fn meta_of_records(manager: &EntityManager, records: &[Object]) -> Result<(), Thrown> {
    let projects = all_related(records, "project")?;
    load(manager, PROJECT, &projects, &META)?;
    let customers = all_related(&projects, "customer")?;
    load(manager, CUSTOMER, &customers, &META)?;
    load(manager, ACTIVITY, &all_related(records, "activity")?, &META)
}

/// `TimesheetLoader`: the tags and the own fields of records, their
/// activities, projects, customers and users, and the teams that have access
/// to them.
pub(super) fn records(manager: &EntityManager, records: &[Object]) -> Result<(), Thrown> {
    load(manager, TIMESHEET, records, &[("entity.tags", "tags")])?;
    load(manager, TIMESHEET, records, &META)?;

    let projects = ids_of(&all_related(records, "project")?)?;
    let customer = [("entity.customer", "customer")];
    let projects = find_by_ids(manager, PROJECT, &projects, &customer)?;
    project_teams(manager, &projects)?;

    let activities = ids_of(&all_related(records, "activity")?)?;
    find_by_ids(manager, ACTIVITY, &activities, &TEAMS)?;

    let users = ids_of(&all_related(records, "user")?)?;
    let users = find_by_ids(manager, USER, &users, &[])?;
    memberships(manager, &users)?;
    // The name and the colour of a user are preferences.
    preferences(manager, &users)
}

/// `createInvoiceQuery()`: the own fields, the customers and the users of
/// invoices.
pub(super) fn invoices(manager: &EntityManager, invoices: &[Object]) -> Result<(), Thrown> {
    load(manager, INVOICE, invoices, &META)?;
    for (class, property) in [(CUSTOMER, "customer"), (USER, "user")] {
        let ids = ids_of(&all_related(invoices, property)?)?;
        find_by_ids(manager, class, &ids, &[])?;
    }
    Ok(())
}
