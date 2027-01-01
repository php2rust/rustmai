//! `src/Voter/TimesheetVoter.php`: what a user can do with a time record.

use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};

use super::permissions::RolePermissionManager;
use super::teams;
use super::voter::Rule;
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::{id, read, related};
use crate::doctrine::getters::local_date;
use crate::doctrine::mapping::TIMESHEET;
use crate::lockdown::Lockdown;
use crate::user::User;

/// `TimesheetVoter::ALLOWED_ATTRIBUTES`.
const ATTRIBUTES: [&str; 13] = [
    "view",
    "start",
    "stop",
    "edit",
    "delete",
    "export",
    "view_rate",
    "edit_rate",
    "edit_export",
    "edit_billable",
    "duplicate",
    "is_owner",
    "create",
];

/// `TimesheetVoter`.
pub(super) struct TimesheetAccess {
    pub(super) permissions: Arc<RolePermissionManager>,
    pub(super) configuration: SystemConfiguration,
    /// A plugin can change the settings at the start of a request, so this
    /// waits for the first question.
    pub(super) lockdown: OnceLock<Lockdown>,
}

/// The current time of a user.
fn now(user: &User) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    Ok(DateTimeImmutable::now().set_timezone(&zone))
}

fn is_visible(entity: &Object) -> Result<bool, Thrown> {
    Ok(read(entity, "visible")?.is_truthy())
}

/// `isProjectLocked($timesheet, $begin)`: nobody can change the records of a
/// project before the day until which it is locked.
pub fn is_project_locked(
    record: &Object,
    begin: Option<&DateTimeImmutable>,
) -> Result<bool, Thrown> {
    let project = related(record, "project")?;
    project.map_or(Ok(false), |project| is_locked_at(&project, begin))
}

/// `$project->isLockedAtDate($begin)`.
pub fn is_locked_at(project: &Object, begin: Option<&DateTimeImmutable>) -> Result<bool, Thrown> {
    let Some(begin) = begin else {
        return Ok(false);
    };
    let locked_until = date_of(&read(project, "lockedUntil")?);
    Ok(locked_until.is_some_and(|date| begin.format("Ymd") <= date.format("Ymd")))
}

impl TimesheetAccess {
    /// `checkActivity($user, $activity)`.
    fn check_activity(&self, user: &User, activity: &Object) -> Result<bool, Thrown> {
        Ok(is_visible(activity)?
            && teams::check_activity(&*self.permissions.viewer(user)?, activity)?)
    }

    /// `checkProject($user, $project)`: a new record needs the access now,
    /// also when an older record of the user has the project.
    fn check_project(&self, user: &User, project: &Object) -> Result<bool, Thrown> {
        let customer = related(project, "customer")?;
        Ok(is_visible(project)?
            && customer.is_none_or(|customer| is_visible(&customer).unwrap_or(false))
            && teams::check_project(&*self.permissions.viewer(user)?, project)?)
    }

    /// `checkProjectAndActivity($user, $timesheet)`. A record that is only
    /// planned can be without them (`allows_none`).
    fn check_both(&self, user: &User, record: &Object, allows_none: bool) -> Result<bool, Thrown> {
        let is_allowed = match related(record, "activity")? {
            Some(activity) => self.check_activity(user, &activity)?,
            None => allows_none,
        };
        if !is_allowed {
            return Ok(false);
        }
        match related(record, "project")? {
            Some(project) => self.check_project(user, &project),
            None => Ok(allows_none),
        }
    }

    /// `isAllowedExported()` and `isAllowedInLockdown()`.
    fn can_change(&self, user: &User, record: &Object) -> Result<bool, Thrown> {
        if read(record, "exported")?.is_truthy()
            && !self.permissions.has(user, "edit_exported_timesheet")?
        {
            return Ok(false);
        }
        let lockdown = self
            .lockdown
            .get_or_init(|| Lockdown::new(&self.configuration));
        if !lockdown.is_active() || self.permissions.has(user, "lockdown_override_timesheet")? {
            return Ok(true);
        }
        let ignores_grace = self.permissions.has(user, "lockdown_grace_timesheet")?;
        let begin = local_date(record, "begin")?;
        let now = now(user)?;
        Ok(begin.is_none_or(|begin| lockdown.is_editable(&begin, &now, ignores_grace)))
    }

    /// The conditions of the record itself, without the role of the user.
    fn is_possible(&self, attribute: &str, user: &User, record: &Object) -> Result<bool, Thrown> {
        let is_running = read(record, "end")?.is_null();
        match attribute {
            "create" => {
                if !self.check_both(user, record, true)? {
                    return Ok(false);
                }
            }
            "duplicate" => {
                if !self.check_both(user, record, false)? {
                    return Ok(false);
                }
            }
            "start" => {
                if !self.check_both(user, record, false)? {
                    return Ok(false);
                }
                if !is_running {
                    // The new record begins now.
                    return Ok(!is_project_locked(record, Some(&now(user)?))?);
                }
            }
            "edit" => {
                if !self.can_change(user, record)? {
                    return Ok(false);
                }
                // The user must be able to correct the begin of a record that
                // cannot be stopped.
                if is_running {
                    return Ok(true);
                }
            }
            "delete" => {
                if !self.can_change(user, record)? {
                    return Ok(false);
                }
            }
            "stop" => {}
            _ => return Ok(true),
        }
        // Only here: the first call gives the dates the time zone that the
        // record has now, and a service can change it later.
        let begin = local_date(record, "begin")?;
        Ok(!is_project_locked(record, begin.as_ref())?)
    }
}

impl Rule for TimesheetAccess {
    const CLASS: &str = "App\\Voter\\TimesheetVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        ATTRIBUTES.contains(&attribute) && object.is_some_and(|object| object.class() == TIMESHEET)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let Some(record) = subject.as_object() else {
            return Ok(false);
        };
        let owner = related(record, "user")?;
        let owner = owner.map(|owner| id(&owner)).transpose()?;
        let is_own = owner == Some(user.id());
        if attribute == "is_owner" {
            return Ok(is_own);
        }
        if !self.is_possible(attribute, user, record)? {
            return Ok(false);
        }
        let action = if attribute == "duplicate" {
            "create"
        } else {
            attribute
        };
        if is_own {
            let permission = format!("{action}_own_timesheet");
            return self.permissions.has(user, &permission);
        }
        Ok(
            teams::check_other_record(&*self.permissions.viewer(user)?, record)?
                && self
                    .permissions
                    .has(user, &format!("{action}_other_timesheet"))?,
        )
    }
}
