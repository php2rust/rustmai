//! `Service/AbsencePermissions.php` and `Controller/TargetUserTrait.php`: what
//! the signed-in user can do for a user.

use kimai_rs::controller::{access_denied, number_of, signed_in};
use kimai_rs::doctrine::entity::{items, read, related};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::{User, teams_of};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::user::user_interface::user_value;

use crate::model::Absence;

const EDIT_OTHER: &str = "edit_other_absence";
const APPROVE_OTHER: &str = "approve_other_absence";
/// A user with one of these can see other users.
const LIST_OTHERS: [&str; 3] = ["hours_other_profile", "view_other_absence", EDIT_OTHER];

pub(crate) fn not_found(message: &str) -> Throwable {
    HttpException::not_found(HttpArgs::message(message)).throwable()
}

/// The stored user with this id.
pub(crate) fn entity(services: &Services, id: i64) -> Result<Option<Object>, Thrown> {
    let manager = services.database.manager()?;
    run_now(manager.find(USER, Value::Int(id)))
}

/// The user with this id, if there is one.
pub(crate) fn find(services: &Services, id: i64) -> Result<Option<User>, Throwable> {
    let user = entity(services, id).map_err(throwable)?;
    let user = user.as_ref().map(User::from_entity).transpose();
    user.map_err(throwable)
}

/// The users of a team, and if each of them leads it.
pub(crate) fn members(team: &Object) -> Result<Vec<(Object, bool)>, Thrown> {
    let mut users = Vec::new();
    for member in items(team, "members")? {
        if let Some(user) = related(&member, "user")? {
            users.push((user, read(&member, "teamlead")?.is_truthy()));
        }
    }
    Ok(users)
}

/// `findApprovingLeads($user)`.
pub(crate) fn approving_leads(services: &Services, user: &Object) -> Result<Vec<User>, Thrown> {
    let owner = User::from_entity(user)?;
    let mut leads: Vec<User> = Vec::new();
    for team in teams_of(user)? {
        for (lead, _) in members(&team)?.iter().filter(|(_, leads)| *leads) {
            let lead = User::from_entity(lead)?;
            let is_known = leads.iter().any(|known| known.id() == lead.id());
            if !is_known
                && lead.id() != owner.id()
                && lead.is_enabled()
                && services.permissions.has(&lead, APPROVE_OTHER)?
            {
                leads.push(lead);
            }
        }
    }
    Ok(leads)
}

/// The signed-in user with the permissions.
pub(crate) struct Access<'a> {
    pub(crate) services: &'a Services,
    pub(crate) user: User,
}

impl<'a> Access<'a> {
    pub(crate) fn new(services: &'a Services) -> Result<Self, Throwable> {
        Ok(Self {
            services,
            user: signed_in(services)?,
        })
    }

    pub(crate) fn has(&self, permission: &str) -> Result<bool, Throwable> {
        self.services.is_granted(permission)
    }

    pub(crate) fn is_own(&self, user: i64) -> bool {
        self.user.id() == user
    }

    /// The user for the address of a page: nothing for the signed-in user.
    pub(crate) fn parameter(&self, user: i64) -> Value {
        if self.is_own(user) {
            Value::Null
        } else {
            user.into()
        }
    }

    /// A user for the templates, which compare it with `app.user`.
    pub(crate) fn value(&self, user: i64) -> Result<Value, Throwable> {
        if self.is_own(user) {
            let user = self.services.user()?;
            return Ok(user.as_ref().map_or(Value::Null, user_value));
        }
        let user = entity(self.services, user).map_err(throwable)?;
        Ok(user.map_or(Value::Null, Value::Object))
    }

    /// `canAccessUser($user)`.
    pub(crate) fn can_access(&self, user: i64) -> Result<bool, Throwable> {
        if self.is_own(user) {
            return Ok(true);
        }
        let Some(user) = entity(self.services, user).map_err(throwable)? else {
            return Ok(false);
        };
        self.services
            .is_granted_on("access_user", &Value::Object(user))
    }

    /// `canListOthers()`.
    pub(crate) fn can_list_others(&self) -> Result<bool, Throwable> {
        for permission in LIST_OTHERS {
            if self.has(permission)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `canEditOthers()`.
    pub(crate) fn can_edit_others(&self) -> Result<bool, Throwable> {
        self.has(EDIT_OTHER)
    }

    /// `check($user, $ownPermission, $otherPermission)`.
    fn check(&self, user: i64, own: &str, other: &str) -> Result<bool, Throwable> {
        if self.is_own(user) {
            return self.has(own);
        }
        Ok(self.has(other)? && self.can_access(user)?)
    }

    /// `canEditFor($user)`.
    pub(crate) fn can_edit(&self, user: i64) -> Result<bool, Throwable> {
        self.check(user, "edit_own_absence", EDIT_OTHER)
    }

    /// `canApproveFor($user)`.
    pub(crate) fn can_approve(&self, user: i64) -> Result<bool, Throwable> {
        self.check(user, "approve_own_absence", APPROVE_OTHER)
    }

    /// `canDelete($absence)`.
    pub(crate) fn can_delete(&self, absence: &Absence) -> Result<bool, Throwable> {
        self.check(absence.user, "delete_own_absence", "delete_other_absence")
    }

    /// `canManageIcs($user)`.
    pub(crate) fn can_manage_calendar(&self, user: i64) -> Result<bool, Throwable> {
        if self.is_own(user) {
            return self.has("absence");
        }
        Ok(self.sees_all()? && self.can_edit_others()?)
    }

    /// `canSeeAllData()`.
    pub(crate) fn sees_all(&self) -> Result<bool, Throwable> {
        Ok(self.services.viewer(&self.user)?.sees_all_data)
    }

    /// `getTargetUser($request)`: the user of the address.
    pub(crate) fn target(&self, request: &RequestHandle) -> Result<User, Throwable> {
        let id = request.with(|request| number_of(request.query(), "user"))?;
        if id <= 0 || self.is_own(id) {
            return Ok(self.user.clone());
        }
        if !self.can_list_others()? {
            return Err(access_denied("You cannot view other users."));
        }
        let user = find(self.services, id)?.ok_or_else(|| not_found("User not found"))?;
        if !self.can_access(id)? {
            return Err(access_denied("You cannot access this user."));
        }
        Ok(user)
    }
}

/// Refuses the request if the answer is no.
pub(crate) fn require(is_allowed: bool) -> Result<(), Throwable> {
    if is_allowed {
        Ok(())
    } else {
        Err(access_denied("Access Denied."))
    }
}
