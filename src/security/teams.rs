//! The rules of `src/Security/RolePermissionManager.php` for entities that
//! are given to teams.

use php2rs_compatibility_tools::value::{Object, Thrown};

use crate::doctrine::entity::{id, items, related};
use crate::repository::query::{Team, Viewer};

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
