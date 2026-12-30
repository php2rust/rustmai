//! `src/Voter/ActivityVoter.php`: what a user can do with an activity.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};

use super::permissions::RolePermissionManager;
use super::teams;
use super::voter::Rule;
use crate::doctrine::entity::related;
use crate::doctrine::mapping::ACTIVITY;
use crate::repository::query::Team;
use crate::user::User;

/// `ActivityVoter::ALLOWED_ATTRIBUTES`.
const ATTRIBUTES: [&str; 7] = [
    "view",
    "edit",
    "budget",
    "time",
    "delete",
    "permissions",
    "access",
];

/// `ActivityVoter`.
pub(super) struct ActivityAccess(pub(super) Arc<RolePermissionManager>);

impl Rule for ActivityAccess {
    const CLASS: &str = "App\\Voter\\ActivityVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        ATTRIBUTES.contains(&attribute) && object.is_some_and(|object| object.class() == ACTIVITY)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(activity) = subject.as_object() else {
            return Ok(false);
        };
        if attribute == "access" {
            return teams::check_activity(&*self.0.viewer(user)?, activity);
        }
        if self.0.has(user, &format!("{attribute}_activity"))? {
            return Ok(true);
        }
        // Nobody can give this to teams.
        if attribute == "delete" {
            return Ok(false);
        }
        let for_leads = self
            .0
            .has(user, &format!("{attribute}_teamlead_activity"))?;
        let for_members = self.0.has(user, &format!("{attribute}_team_activity"))?;
        if !for_leads && !for_members {
            return Ok(false);
        }
        let viewer = self.0.viewer(user)?;
        // The user needs the teams of each level before one team is enough.
        if !teams::check_activity(&viewer, activity)? {
            return Ok(false);
        }
        let rule = |team: &Team| for_members || team.is_led;
        if teams::has_team_of(&viewer, activity, rule)? {
            return Ok(true);
        }
        // A global activity has no project.
        let Some(project) = related(activity, "project")? else {
            return Ok(false);
        };
        if teams::has_team_of(&viewer, &project, rule)? {
            return Ok(true);
        }
        related(&project, "customer")?.map_or(Ok(false), |customer| {
            teams::has_team_of(&viewer, &customer, rule)
        })
    }
}
