//! `src/Voter/CustomerVoter.php`: what a user can do with a customer.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};

use super::permissions::RolePermissionManager;
use super::teams;
use super::voter::Rule;
use crate::doctrine::mapping::CUSTOMER;
use crate::user::User;

/// `CustomerVoter::ALLOWED_ATTRIBUTES`.
const ATTRIBUTES: [&str; 10] = [
    "view",
    "create",
    "edit",
    "budget",
    "time",
    "delete",
    "permissions",
    "comments",
    "details",
    "access",
];

/// `CustomerVoter`.
pub(super) struct CustomerAccess(pub(super) Arc<RolePermissionManager>);

impl Rule for CustomerAccess {
    const CLASS: &str = "App\\Voter\\CustomerVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        ATTRIBUTES.contains(&attribute) && object.is_some_and(|object| object.class() == CUSTOMER)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(customer) = subject.as_object() else {
            return Ok(false);
        };
        if attribute == "access" {
            return teams::check_customer(&*self.0.viewer(user)?, customer);
        }
        if self.0.has(user, &format!("{attribute}_customer"))? {
            return Ok(true);
        }
        // Nobody can give these to teams.
        if ["create", "delete"].contains(&attribute) {
            return Ok(false);
        }
        let for_leads = self
            .0
            .has(user, &format!("{attribute}_teamlead_customer"))?;
        let for_members = self.0.has(user, &format!("{attribute}_team_customer"))?;
        if !for_leads && !for_members {
            return Ok(false);
        }
        teams::has_team_of(&*self.0.viewer(user)?, customer, |team| {
            for_members || team.is_led
        })
    }
}
