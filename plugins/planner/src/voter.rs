//! `Voter/PlannedActivityVoter.php`.

use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::plugin::OwnVoter;
use kimai_rs::security::permissions::RolePermissionManager;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{Object, Thrown};

use crate::entity::PLANNED_ACTIVITY;

pub(crate) const VIEW: &str = "view";
pub(crate) const CREATE: &str = "create";
pub(crate) const EDIT: &str = "edit";
pub(crate) const DELETE: &str = "delete";

/// `PlannedActivityVoter`.
pub(crate) struct PlannedActivityVoter;

impl OwnVoter for PlannedActivityVoter {
    fn class(&self) -> &'static str {
        PLANNED_ACTIVITY
    }

    fn attributes(&self) -> &'static [&'static str] {
        &[VIEW, CREATE, EDIT, DELETE]
    }

    fn vote(
        &self,
        attribute: &str,
        activity: &Object,
        user: &User,
        permissions: &RolePermissionManager,
    ) -> Result<bool, Thrown> {
        let has = |permission: &str| permissions.has(user, permission);
        let target = related(activity, "user")?.as_ref().map(id).transpose()?;
        let other = target.filter(|target| *target != user.id());
        let leads = |target| {
            let viewer = permissions.viewer(user)?;
            Ok::<_, Thrown>(viewer.leads(target))
        };
        if attribute == VIEW {
            return match other {
                None => has("view_planner"),
                Some(target) => Ok(has("view_all_data")?
                    || has("view_all_planner")?
                    || (leads(target)? && has("view_other_planner")?)),
            };
        }
        // Without this right, the user sees the reserved time only.
        let is_reserved = related(activity, "reservation")?.is_some();
        if is_reserved && !has("plan_reservations_planner")? {
            return Ok(false);
        }
        if !has(&format!("{attribute}_planner"))? {
            return Ok(false);
        }
        match other {
            None => Ok(true),
            Some(target) => {
                Ok(has("view_all_data")? || (leads(target)? && has("edit_other_planner")?))
            }
        }
    }
}
