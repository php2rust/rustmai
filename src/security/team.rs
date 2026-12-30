//! `src/Voter/TeamVoter.php`: what a user can do with a team.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};

use super::permissions::RolePermissionManager;
use super::voter::Rule;
use crate::doctrine::entity::id_of;
use crate::doctrine::mapping::TEAM;
use crate::user::User;

/// `TeamVoter::ALLOWED_ATTRIBUTES`.
const ATTRIBUTES: [&str; 3] = ["view", "edit", "delete"];

/// `TeamVoter`.
pub(super) struct TeamAccess(pub(super) Arc<RolePermissionManager>);

impl Rule for TeamAccess {
    const CLASS: &str = "App\\Voter\\TeamVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        ATTRIBUTES.contains(&attribute) && object.is_some_and(|object| object.class() == TEAM)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(team) = subject.as_object() else {
            return Ok(false);
        };
        if !user.is_admin() && !user.is_super_admin() {
            let id = id_of(team)?;
            let viewer = self.0.viewer(user)?;
            let mut led = viewer.teams.iter().filter(|team| team.is_led);
            if !led.any(|team| Some(team.id) == id) {
                return Ok(false);
            }
        }
        self.0.has(user, &format!("{attribute}_team"))
    }
}
