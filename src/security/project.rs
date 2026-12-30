//! `src/Voter/ProjectVoter.php`: what a user can do with a project.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};

use super::permissions::RolePermissionManager;
use super::teams;
use super::voter::Rule;
use crate::doctrine::entity::related;
use crate::doctrine::mapping::PROJECT;
use crate::repository::query::Team;
use crate::user::User;

/// `ProjectVoter::ALLOWED_ATTRIBUTES`.
const ATTRIBUTES: [&str; 9] = [
    "view",
    "edit",
    "budget",
    "time",
    "delete",
    "permissions",
    "comments",
    "details",
    "access",
];

/// `ProjectVoter`.
pub(super) struct ProjectAccess(pub(super) Arc<RolePermissionManager>);

impl Rule for ProjectAccess {
    const CLASS: &str = "App\\Voter\\ProjectVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        ATTRIBUTES.contains(&attribute) && object.is_some_and(|object| object.class() == PROJECT)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(project) = subject.as_object() else {
            return Ok(false);
        };
        if attribute == "access" {
            return teams::check_project(&*self.0.viewer(user)?, project);
        }
        if self.0.has(user, &format!("{attribute}_project"))? {
            return Ok(true);
        }
        // Nobody can give this to teams.
        if attribute == "delete" {
            return Ok(false);
        }
        let for_leads = self.0.has(user, &format!("{attribute}_teamlead_project"))?;
        let for_members = self.0.has(user, &format!("{attribute}_team_project"))?;
        if !for_leads && !for_members {
            return Ok(false);
        }
        let viewer = self.0.viewer(user)?;
        // The user needs the teams of each level before one team is enough.
        if !teams::check_project(&*viewer, project)? {
            return Ok(false);
        }
        let rule = |team: &Team| for_members || team.is_led;
        if teams::has_team_of(&*viewer, project, rule)? {
            return Ok(true);
        }
        related(project, "customer")?.map_or(Ok(false), |customer| {
            teams::has_team_of(&*viewer, &customer, rule)
        })
    }
}
