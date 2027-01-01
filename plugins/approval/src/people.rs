//! `Toolbox/SecurityTool.php` and the users of `WeekReportController`.

use kimai_rs::controller::signed_in;
use kimai_rs::doctrine::entity::{id, items, read, related};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::repository::user::find_enabled;
use kimai_rs::services::Services;
use kimai_rs::user::{User, teams_of};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

use crate::settings::{INCLUDE_ADMIN, Settings};
use crate::{VIEW_ALL, VIEW_TEAM};

/// Whose weeks a user can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    All,
    Teams,
    Own,
}

impl Scope {
    pub(crate) fn of(services: &Services) -> Result<Self, Throwable> {
        Ok(if services.is_granted(VIEW_ALL)? {
            Self::All
        } else if services.is_granted(VIEW_TEAM)? {
            Self::Teams
        } else {
            Self::Own
        })
    }
}

/// The stored user with this id.
pub(crate) fn find(services: &Services, id: i64) -> Result<Option<Object>, Thrown> {
    let manager = services.database.manager()?;
    run_now(manager.find(USER, Value::Int(id)))
}

/// A team of a user.
pub(crate) struct Team {
    pub(crate) leads: Vec<Object>,
    pub(crate) users: Vec<Object>,
}

impl Team {
    pub(crate) fn of(team: &Object) -> Result<Self, Thrown> {
        let mut found = Self {
            leads: Vec::new(),
            users: Vec::new(),
        };
        for member in items(team, "members")? {
            let Some(user) = related(&member, "user")? else {
                continue;
            };
            if read(&member, "teamlead")?.is_truthy() {
                found.leads.push(user.clone());
            }
            found.users.push(user);
        }
        Ok(found)
    }

    /// The teams of a user.
    pub(crate) fn all(user: &Object) -> Result<Vec<Self>, Thrown> {
        teams_of(user)?.iter().map(Self::of).collect()
    }

    pub(crate) fn is_led_by(&self, user: i64) -> Result<bool, Thrown> {
        has(&self.leads, user)
    }

    pub(crate) fn has(&self, user: i64) -> Result<bool, Thrown> {
        has(&self.users, user)
    }
}

fn has(users: &[Object], wanted: i64) -> Result<bool, Thrown> {
    for user in users {
        if id(user)? == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// All users that the signed-in user can see. PHP compares them by their
/// names, so the second user with the same name is not in a team.
fn visible(services: &Services, user: &User) -> Result<Vec<User>, Throwable> {
    let read = || match find(services, user.id())? {
        Some(entity) => Team::all(&entity),
        None => Ok(Vec::new()),
    };
    let mut users = match Scope::of(services)? {
        Scope::All => return enabled(services).map_err(throwable),
        Scope::Own => Vec::new(),
        Scope::Teams => {
            let mut users = Vec::new();
            for team in read().map_err(throwable)? {
                if team.is_led_by(user.id()).map_err(throwable)? {
                    let members = team.users.iter().map(User::from_entity);
                    users.extend(members.collect::<Result<Vec<_>, _>>().map_err(throwable)?);
                } else {
                    users.push(user.clone());
                }
            }
            users
        }
    };
    if users.is_empty() {
        users.push(user.clone());
    }
    let mut known: Vec<User> = Vec::new();
    for user in users {
        if !known
            .iter()
            .any(|other| other.display_name() == user.display_name())
        {
            known.push(user);
        }
    }
    Ok(known)
}

/// The enabled users.
pub(crate) fn enabled(services: &Services) -> Result<Vec<User>, Thrown> {
    let users = find_enabled(services.database.manager()?)?;
    users.iter().map(User::from_entity).collect()
}

/// The enabled users who are not super administrators, by their ids.
pub(crate) fn employees(services: &Services) -> Result<Vec<User>, Thrown> {
    let mut users = enabled(services)?;
    users.retain(|user| !user.is_super_admin());
    users.sort_by_key(User::id);
    Ok(users)
}

fn sort(users: &mut [User]) {
    users.sort_by_cached_key(|user| user.username().to_ascii_uppercase());
}

/// `getUsers()` of `SecurityTool`.
pub(crate) fn with_overtime(services: &Services) -> Result<Vec<User>, Throwable> {
    let user = signed_in(services)?;
    let mut users = visible(services, &user)?;
    users.retain(|user| user.is_enabled() && !user.is_system_account() && !user.is_super_admin());
    sort(&mut users);
    if users.is_empty() {
        users.push(user);
    }
    Ok(users)
}

/// `getUsers($includeOwnForTeam)` of `WeekReportController`.
pub(crate) fn with_weeks(
    services: &Services,
    settings: &Settings,
    includes_own: bool,
) -> Result<Vec<User>, Throwable> {
    let user = signed_in(services)?;
    let mut users = visible(services, &user)?;
    if !includes_own && Scope::of(services)? == Scope::Teams {
        users.retain(|other| other.id() != user.id());
    }
    let includes_admin = settings.text(INCLUDE_ADMIN) == "1";
    users.retain(|user| user.is_enabled() && (includes_admin || !user.is_super_admin()));
    sort(&mut users);
    Ok(users)
}

/// Tells if the signed-in user can see and change the weeks of a user: their
/// own, those of a team, or all. The original checks that only in the API.
pub(crate) fn can_manage(services: &Services, user: i64) -> Result<bool, Throwable> {
    let scope = Scope::of(services)?;
    let current = signed_in(services)?;
    if scope == Scope::All || current.id() == user {
        return Ok(true);
    }
    Ok(scope == Scope::Teams && shares_team(services, current.id(), user)?)
}

/// `checkIfUserInTeam($user, $selectedUserId)`.
pub(crate) fn shares_team(services: &Services, user: i64, other: i64) -> Result<bool, Throwable> {
    let Some(user) = find(services, user).map_err(throwable)? else {
        return Ok(false);
    };
    for team in Team::all(&user).map_err(throwable)? {
        if team.has(other).map_err(throwable)? {
            return Ok(true);
        }
    }
    Ok(false)
}
