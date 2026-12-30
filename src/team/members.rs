//! `replaceTeamMembersFromForm()` of `src/API/TeamController.php`: the members
//! that a client of the API wants.

use std::collections::BTreeSet;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

use super::{TEAM_SIDE, add_member, remove_member};
use crate::doctrine::entity::{id_of, items, read, related, write};
use crate::doctrine::mapping::TEAM_MEMBER;

/// A stored membership before a form changed it.
pub struct Membership {
    user_id: i64,
    member: Object,
    user: Object,
    is_teamlead: bool,
}

impl Membership {
    /// The membership, if it is that of a stored user.
    fn of(member: &Object) -> Result<Option<Self>, Thrown> {
        let Some(user) = related(member, "user")? else {
            return Ok(None);
        };
        let Some(user_id) = id_of(&user)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            user_id,
            member: member.clone(),
            user,
            is_teamlead: read(member, "teamlead")?.is_truthy(),
        }))
    }

    /// Gives a member this user and this role.
    fn apply_to(&self, member: &Object, team: &Object) -> Result<(), Thrown> {
        write(member, "user", Value::Object(self.user.clone()))?;
        write(member, "teamlead", Value::Bool(self.is_teamlead))?;
        write(member, "team", Value::Object(team.clone()))
    }
}

/// `collectMembersByUserId($team)`.
///
/// # Errors
///
/// What the database reports.
pub fn collect(team: &Object) -> Result<Vec<Membership>, Thrown> {
    let members = items(team, "members")?;
    let members = members.iter().map(Membership::of);
    members.filter_map(Result::transpose).collect()
}

/// The position of the stored membership that gets a wanted user: the own one
/// of the user, or else one that no later user needs, or else the first one.
fn best_for(user_id: i64, later: &[Membership], available: &[Membership]) -> Option<usize> {
    let own = available.iter().position(|known| known.user_id == user_id);
    let is_free = |known: &Membership| later.iter().all(|other| other.user_id != known.user_id);
    let first = (!available.is_empty()).then_some(0);
    own.or_else(|| available.iter().position(is_free)).or(first)
}

/// Gives the team only the members that a form wants. The stored memberships
/// are used again, because the database refuses a second one of a user.
///
/// # Errors
///
/// What the database reports.
pub fn replace(
    manager: &EntityManager,
    team: &Object,
    wanted: &[Object],
    mut available: Vec<Membership>,
) -> Result<(), Thrown> {
    let mut desired = Vec::new();
    let mut seen = BTreeSet::new();
    for member in wanted {
        if let Some(membership) = Membership::of(member)?
            && seen.insert(membership.user_id)
        {
            desired.push(membership);
        }
    }

    // The form can have changed the users of the stored memberships.
    for member in items(team, "members")? {
        if !available
            .iter()
            .any(|known| Arc::ptr_eq(&known.member, &member))
        {
            remove_member(team, &member)?;
        }
    }
    for known in &available {
        known.apply_to(&known.member, team)?;
    }
    for member in items(team, "members")? {
        remove_member(team, &member)?;
    }

    for (index, membership) in desired.iter().enumerate() {
        let later = desired.get(index + 1..).unwrap_or_default();
        let member = match best_for(membership.user_id, later, &available) {
            Some(position) => available.remove(position).member,
            None => construct(TEAM_MEMBER, &[])?,
        };
        membership.apply_to(&member, team)?;
        add_member(team, &member, &TEAM_SIDE)?;
    }
    for unused in &available {
        run_now(manager.remove(&unused.member))?;
    }
    Ok(())
}
