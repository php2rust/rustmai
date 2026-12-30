//! The rules of `src/Security/RolePermissionManager.php` for entities that
//! are given to teams.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::collection_object;
use php2rs_doctrine_orm::run_now::run_now;

use crate::doctrine::entity::{id, read, related};
use crate::repository::query::{Team, Viewer};

/// The entities of a collection.
fn items(entity: &Object, property: &str) -> Result<Vec<Object>, Thrown> {
    let collection = read(entity, property)?;
    let values = run_now(collection_object::get_values(&collection))?;
    let items = values.into_iter().filter_map(|value| match value {
        Value::Object(item) => Some(item),
        _ => None,
    });
    Ok(items.collect())
}

/// The user sees all data, there is no team, or the user has one of the
/// teams in the way that a rule needs.
fn has_team(viewer: &Viewer, teams: &[Object], rule: fn(&Team) -> bool) -> Result<bool, Thrown> {
    Ok(viewer.sees_all_data || teams.is_empty() || shares_team(viewer, teams, rule)?)
}

/// The user has one of the teams in the way that a rule needs.
fn shares_team(
    viewer: &Viewer,
    teams: &[Object],
    rule: impl Fn(&Team) -> bool,
) -> Result<bool, Thrown> {
    for team in teams {
        let id = id(team)?;
        if viewer.teams.iter().any(|own| own.id == id && rule(own)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `checkTeamAccess($entity->getTeams(), $user)`.
fn check_entity(viewer: &Viewer, entity: &Object) -> Result<bool, Thrown> {
    // Nothing must be loaded for a user without restrictions.
    Ok(viewer.sees_all_data || has_team(viewer, &items(entity, "teams")?, |_| true)?)
}

/// `checkTeamAccessCustomer($customer, $user)`.
///
/// # Errors
///
/// What the database reports.
pub fn check_customer(viewer: &Viewer, customer: &Object) -> Result<bool, Thrown> {
    check_entity(viewer, customer)
}

/// The user has one of the teams of the entity in the way that a rule needs
/// (`isTeamleadOf()` and `isInTeam()`). An entity without a team gives
/// `false`.
///
/// # Errors
///
/// What the database reports.
pub fn has_team_of(
    viewer: &Viewer,
    entity: &Object,
    rule: impl Fn(&Team) -> bool,
) -> Result<bool, Thrown> {
    shares_team(viewer, &items(entity, "teams")?, rule)
}

/// `checkTeamAccessProject($project, $user)`.
///
/// # Errors
///
/// What the database reports.
pub fn check_project(viewer: &Viewer, project: &Object) -> Result<bool, Thrown> {
    if let Some(customer) = related(project, "customer")?
        && !check_entity(viewer, &customer)?
    {
        return Ok(false);
    }
    check_entity(viewer, project)
}

/// `checkTeamAccessActivity($activity, $user)`.
///
/// # Errors
///
/// What the database reports.
pub fn check_activity(viewer: &Viewer, activity: &Object) -> Result<bool, Thrown> {
    if let Some(project) = related(activity, "project")?
        && !check_project(viewer, &project)?
    {
        return Ok(false);
    }
    check_entity(viewer, activity)
}

/// `checkTeamAccessTimesheet($timesheet, $user)` for the record of another
/// user. The user must lead a team of the owner. An owner without a team is
/// not protected.
///
/// # Errors
///
/// What the database reports.
pub fn check_other_record(viewer: &Viewer, record: &Object) -> Result<bool, Thrown> {
    if let Some(project) = related(record, "project")?
        && !check_project(viewer, &project)?
    {
        return Ok(false);
    }
    if let Some(activity) = related(record, "activity")?
        && !check_activity(viewer, &activity)?
    {
        return Ok(false);
    }
    if viewer.sees_all_data {
        return Ok(true);
    }
    let mut teams = Vec::new();
    if let Some(owner) = related(record, "user")? {
        for membership in items(&owner, "memberships")? {
            teams.extend(related(&membership, "team")?);
        }
    }
    has_team(viewer, &teams, |team| team.is_led)
}
