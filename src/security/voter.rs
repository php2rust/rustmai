//! The voters of `src/Voter/*.php` whose subjects are ported.

use std::borrow::Cow;
use std::iter;
use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::authorization::voter::voter::{self, Voter};
use symfony_security_core::authorization::voter::voter_interface::{Vote, VoterInterface};
use symfony_security_core::user::UserInterface as _;

use super::activity::ActivityAccess;
use super::api::ApiVoter;
use super::customer::CustomerAccess;
use super::invoice::InvoiceAccess;
use super::permissions::{self, RolePermissionManager};
use super::project::ProjectAccess;
use super::team::TeamAccess;
use super::timesheet::TimesheetAccess;
use crate::configuration::SystemConfiguration;
use crate::doctrine::mapping::USER;
use crate::plugin::plugins;
use crate::timesheet::TrackingMode;
use crate::user::User;

/// The rule of a voter: a vote on an attribute that the voter supports.
pub(super) trait Rule: Send + Sync {
    /// The name of the class.
    const CLASS: &str;

    /// `supports($attribute, $subject)`.
    fn supports(&self, attribute: &str, subject: &Value) -> bool;

    /// `voteOnAttribute($attribute, $subject, $token)` for a token with a
    /// user of the application.
    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown>;
}

/// A rule as a voter of Symfony.
struct RuleVoter<T>(T);

fn attribute_name(attribute: &Value) -> Option<String> {
    let Value::String(name) = attribute else {
        return None;
    };
    Some(name.to_string_lossy().into_owned())
}

impl<T: Rule> Voter for RuleVoter<T> {
    fn supports(&self, attribute: &Value, subject: &Value) -> Result<bool, Error> {
        Ok(attribute_name(attribute).is_some_and(|name| self.0.supports(&name, subject)))
    }

    fn vote_on_attribute(
        &self,
        attribute: &Value,
        subject: &Value,
        token: &TokenRef,
        _: Option<&mut Vote>,
    ) -> Result<bool, Error> {
        let user = token.get_user();
        let (Some(name), Some(user)) =
            (attribute_name(attribute), user.as_ref().and_then(User::of))
        else {
            return Ok(false);
        };
        self.0.vote(&name, subject, user).map_err(Error::thrown)
    }
}

impl<T: Rule> VoterInterface for RuleVoter<T> {
    fn vote(
        &self,
        token: &TokenRef,
        subject: &Value,
        attributes: &[Value],
        vote: Option<&mut Vote>,
    ) -> Result<i32, Error> {
        voter::vote(self, token, subject, attributes, vote)
    }

    fn name(&self) -> String {
        T::CLASS.to_owned()
    }
}

/// `RolePermissionVoter`: a permission without a subject.
struct RolePermission(Arc<RolePermissionManager>);

impl Rule for RolePermission {
    const CLASS: &str = "App\\Voter\\RolePermissionVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        subject.is_null() && permissions::is_registered(attribute)
    }

    fn vote(&self, attribute: &str, _: &Value, user: &User) -> Result<bool, Thrown> {
        self.0.has(user, attribute)
    }
}

/// `UserVoter`: what a user can do with a user account.
struct UserAccess(Arc<RolePermissionManager>);

/// `UserVoter::ALLOWED_ATTRIBUTES`.
const USER_ATTRIBUTES: [&str; 15] = [
    "access_user",
    "view",
    "edit",
    "roles",
    "teams",
    "password",
    "2fa",
    "delete",
    "preferences",
    "api-token",
    "hourly-rate",
    "view_team_member",
    "contract",
    "hours",
    "supervisor",
];

/// The attributes for which the user must be able to give each role of the
/// other user.
const ROLE_BOUND_ATTRIBUTES: [&str; 4] = ["api-token", "password", "roles", "edit"];

/// The user of an object: the signed-in user, or an entity.
fn user_of(subject: &Value) -> Result<Option<Cow<'_, User>>, Thrown> {
    let Some(subject) = subject.as_object() else {
        return Ok(None);
    };
    if let Some(user) = subject.downcast_ref::<User>() {
        return Ok(Some(Cow::Borrowed(user)));
    }
    User::from_entity(subject).map(|user| Some(Cow::Owned(user)))
}

impl UserAccess {
    /// `canManageAllRolesOf($subject, $user)`.
    fn can_manage_roles(subject: &User, user: &User) -> bool {
        subject
            .get_roles()
            .iter()
            .all(|role| user.can_assign_role(role))
    }
}

impl Rule for UserAccess {
    const CLASS: &str = "App\\Voter\\UserVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        subject
            .as_object()
            .is_some_and(|subject| subject.class() == USER)
            && USER_ATTRIBUTES.contains(&attribute)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(subject) = user_of(subject)? else {
            return Ok(false);
        };
        let subject = &*subject;
        let is_own = subject.id() == user.id();
        match attribute {
            "contract" => return self.0.has(user, "contract_other_profile"),
            "access_user" => {
                return self.0.can_access(subject, user, true);
            }
            "view_team_member" => return Ok(is_own && self.0.has(user, "view_team_member")?),
            "delete" => {
                return Ok(!is_own
                    && self.0.has(user, "delete_user")?
                    && Self::can_manage_roles(subject, user)
                    && self.0.can_access(subject, user, false)?);
            }
            "password" if !subject.is_internal() => return Ok(false),
            "2fa" => return Ok(is_own || user.is_super_admin()),
            "supervisor" if is_own => return Ok(user.is_super_admin()),
            _ => {}
        }
        if ROLE_BOUND_ATTRIBUTES.contains(&attribute) && !Self::can_manage_roles(subject, user) {
            return Ok(false);
        }
        if is_own {
            return self.0.has(user, &format!("{attribute}_own_profile"));
        }
        Ok(self.0.has(user, &format!("{attribute}_other_profile"))?
            && self.0.can_access(subject, user, false)?)
    }
}

/// `QuickEntryVoter`.
struct QuickEntry {
    permissions: Arc<RolePermissionManager>,
    configuration: SystemConfiguration,
}

impl Rule for QuickEntry {
    const CLASS: &str = "App\\Voter\\QuickEntryVoter";

    fn supports(&self, attribute: &str, _: &Value) -> bool {
        attribute == "quick-entry"
    }

    fn vote(&self, _: &str, _: &Value, user: &User) -> Result<bool, Thrown> {
        if !self.permissions.has(user, "weekly_own_timesheet")?
            || !self.permissions.has(user, "edit_own_timesheet")?
        {
            return Ok(false);
        }
        let mode = TrackingMode::active(&self.configuration)?;
        Ok(mode.can_edit_duration() || mode.can_edit_end())
    }
}

/// `ReportingVoter`.
struct Reporting(Arc<RolePermissionManager>);

impl Reporting {
    /// The permissions that a report needs with `view_reporting`.
    fn needed(attribute: &str) -> Option<&'static [&'static str]> {
        match attribute {
            "report:customer" => Some(&["customer_reporting"]),
            "report:other" => Some(&["view_other_reporting", "view_other_timesheet"]),
            "report:project" => Some(&["project_reporting"]),
            "report:user" => Some(&[]),
            _ => None,
        }
    }
}

impl Rule for Reporting {
    const CLASS: &str = "App\\Voter\\ReportingVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        subject.is_null() && Self::needed(attribute).is_some()
    }

    fn vote(&self, attribute: &str, _: &Value, user: &User) -> Result<bool, Thrown> {
        let needed = Self::needed(attribute).unwrap_or_default();
        for permission in iter::once(&"view_reporting").chain(needed) {
            if !self.0.has(user, permission)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// `EntityMultiRoleVoter`: a permission for any customer, project or
/// activity, whose name is the subject.
struct EntityListing(Arc<RolePermissionManager>);

impl EntityListing {
    /// The permissions of which one is enough, without the subject.
    fn alternatives(attribute: &str) -> Option<&'static [&'static str]> {
        match attribute {
            "details" => Some(&["details", "details_teamlead", "details_team"]),
            "budget_money" => Some(&["budget", "budget_teamlead", "budget_team"]),
            "budget_time" => Some(&["time", "time_teamlead", "time_team"]),
            "budget_any" => Some(&[
                "budget",
                "budget_teamlead",
                "budget_team",
                "time",
                "time_teamlead",
                "time_team",
            ]),
            "listing" => Some(&["view", "view_team", "view_teamlead"]),
            _ => None,
        }
    }
}

impl Rule for EntityListing {
    const CLASS: &str = "App\\Voter\\EntityMultiRoleVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let is_entity = attribute_name(subject)
            .is_some_and(|name| ["customer", "project", "activity"].contains(&name.as_str()));
        is_entity && Self::alternatives(attribute).is_some()
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let subject = attribute_name(subject).unwrap_or_default();
        for permission in Self::alternatives(attribute).unwrap_or_default() {
            if self.0.has(user, &format!("{permission}_{subject}"))? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// A voter of a plugin, for the entities of the plugin.
pub trait OwnVoter: Sync {
    /// The class of the entities.
    fn class(&self) -> &'static str;

    /// The attributes that the voter knows.
    fn attributes(&self) -> &'static [&'static str];

    /// `voteOnAttribute($attribute, $subject, $token)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    fn vote(
        &self,
        attribute: &str,
        subject: &Object,
        user: &User,
        permissions: &RolePermissionManager,
    ) -> Result<bool, Thrown>;
}

/// The voter of a plugin with the permissions of the request.
struct PluginAccess {
    voter: &'static dyn OwnVoter,
    permissions: Arc<RolePermissionManager>,
}

impl Rule for PluginAccess {
    const CLASS: &str = "KimaiPlugin\\Voter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let subject = subject.as_object();
        subject.is_some_and(|subject| subject.instance_of(self.voter.class()))
            && self.voter.attributes().contains(&attribute)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        subject.as_object().map_or(Ok(false), |subject| {
            let permissions = &self.permissions;
            self.voter.vote(attribute, subject, user, permissions)
        })
    }
}

/// The voters of the application and of the plugins.
pub fn voters(
    permissions: &Arc<RolePermissionManager>,
    configuration: &SystemConfiguration,
) -> Vec<Box<dyn VoterInterface>> {
    let mut voters = own_voters(permissions, configuration);
    for voter in plugins().iter().flat_map(|plugin| plugin.voters()) {
        voters.push(Box::new(RuleVoter(PluginAccess {
            voter: *voter,
            permissions: Arc::clone(permissions),
        })));
    }
    voters
}

/// The voters of the application.
fn own_voters(
    permissions: &Arc<RolePermissionManager>,
    configuration: &SystemConfiguration,
) -> Vec<Box<dyn VoterInterface>> {
    vec![
        Box::new(RuleVoter(RolePermission(Arc::clone(permissions)))),
        Box::new(RuleVoter(UserAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(QuickEntry {
            permissions: Arc::clone(permissions),
            configuration: configuration.clone(),
        })),
        Box::new(RuleVoter(Reporting(Arc::clone(permissions)))),
        Box::new(RuleVoter(TimesheetAccess {
            permissions: Arc::clone(permissions),
            configuration: configuration.clone(),
            lockdown: OnceLock::new(),
        })),
        Box::new(RuleVoter(CustomerAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(ProjectAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(ActivityAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(TeamAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(InvoiceAccess(Arc::clone(permissions)))),
        Box::new(RuleVoter(EntityListing(Arc::clone(permissions)))),
        Box::new(ApiVoter(Arc::clone(permissions))),
    ]
}
