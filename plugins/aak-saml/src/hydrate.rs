//! `Service/SamlDataHydrateService.php`: puts the claims into the user, the
//! teams and the one who leads them.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, items, read, read_text, related, write};
use kimai_rs::doctrine::mapping::{TEAM, USER};
use kimai_rs::team;
use kimai_rs::user::entity::add_role;
use kimai_rs::user::external::set_auth;
use kimai_rs::user::service::UserService;
use kimai_rs::user::{ROLE_TEAMLEAD, remove_role, teams_of};
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

use crate::claims::{Claims, refused};
use crate::entity::{TEAM_META, Unit, set_values};

const TITLE_LENGTH: usize = 50;
const ALIAS_LENGTH: usize = 60;
const ACCOUNT_LENGTH: usize = 30;
const USERNAME_LENGTH: usize = 64;
const TEAM_NAME_LENGTH: usize = 100;
/// The way that a user signs in whom only the claims of others name.
const AUTH: &str = "aak_saml";

/// `SamlDataHydrateService`.
pub(crate) struct Hydrator<'a> {
    pub database: &'a RequestDatabase,
    pub users: UserService,
}

/// `truncate($value, $maxLength)`.
fn truncate(value: &str, length: usize) -> String {
    value.chars().take(length).collect()
}

/// The name of a team. The id of the unit and the address of the manager make
/// it different from others, so only the name of the unit is cut.
fn team_name(unit: &Unit<'_>) -> String {
    let suffix = if unit.manager_email.is_empty() {
        format!(" ({})", unit.id)
    } else {
        format!(" ({}, {})", unit.id, unit.manager_email)
    };
    let left = TEAM_NAME_LENGTH.saturating_sub(suffix.chars().count());
    let name = truncate(unit.name, left) + &suffix;
    // The characters of PHP's `trim()`.
    name.trim_matches([' ', '\n', '\r', '\t', '\u{b}', '\0'])
        .to_owned()
}

/// `$member->isTeamlead()`.
fn is_lead(membership: &Object) -> Result<bool, Thrown> {
    Ok(read(membership, "teamlead")?.is_truthy())
}

/// `getTeamleads()`.
fn leads(team: &Object) -> Result<Vec<Object>, Thrown> {
    let mut leads = Vec::new();
    for member in items(team, "members")? {
        if is_lead(&member)? {
            leads.extend(related(&member, "user")?);
        }
    }
    Ok(leads)
}

/// `isTeamlead()` of a user, for all teams.
fn leads_a_team(user: &Object) -> Result<bool, Thrown> {
    for membership in items(user, "memberships")? {
        if is_lead(&membership)? {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Hydrator<'_> {
    /// `hydrate($user, $samlDto)`.
    ///
    /// # Errors
    ///
    /// A value breaks a rule, or the database does not take it.
    pub(crate) fn hydrate(&self, user: &Object, claims: &Claims) -> Result<(), Thrown> {
        let manager = self.manager(claims)?;
        let (id, name) = claims.member_unit();
        let unit = Unit {
            id,
            name,
            manager_email: &claims.manager_email,
            manager_name: &claims.manager_name,
        };
        let team = self.team(&unit, claims)?;
        if let Some(manager) = &manager {
            self.set_lead(&team, manager)?;
        }
        self.change_user(user, claims, manager.as_ref(), &team)?;
        if !claims.is_teamlead() {
            return Ok(());
        }

        let (id, name) = claims.unit();
        let unit = Unit {
            id,
            name,
            manager_email: &claims.email,
            manager_name: &claims.display_name,
        };
        self.set_lead(&self.team(&unit, claims)?, user)?;
        let username = read_text(user, "username")?;
        for team in teams_of(user)? {
            let Some(membership) = team::membership(&team, user)? else {
                continue;
            };
            if !is_lead(&membership)? {
                continue;
            }
            for member in team::users(&team)? {
                let name = read_text(&member, "username")?;
                if !claims.has_employee(&name) && name != username {
                    team::remove_user(&team, &member)?;
                }
            }
        }
        Ok(())
    }

    /// `hydrateUser($user, $samlDto, $teamLead, $memberTeam)`.
    fn change_user(
        &self,
        user: &Object,
        claims: &Claims,
        manager: Option<&Object>,
        team: &Object,
    ) -> Result<(), Thrown> {
        let (_, unit) = claims.unit();
        for (property, value, length) in [
            ("title", unit, TITLE_LENGTH),
            ("accountNumber", &claims.az_ident, ACCOUNT_LENGTH),
            ("alias", &claims.display_name, ALIAS_LENGTH),
        ] {
            write(user, property, truncate(value, length).into())?;
        }
        let supervisor = manager.map_or(Value::Null, |manager| Value::Object(manager.clone()));
        write(user, "supervisor", supervisor)?;
        if claims.is_teamlead() {
            add_role(user, ROLE_TEAMLEAD)?;
        }
        // A user is a member of only one team.
        let id = id_of(team)?;
        for membership in items(user, "memberships")? {
            if is_lead(&membership)? {
                continue;
            }
            if let Some(other) = related(&membership, "team")?
                && id_of(&other)? != id
            {
                team::remove_user(&other, user)?;
            }
        }
        team::add_team(user, team)?;
        self.users.save(user).map_err(SaveError::into_thrown)
    }

    /// `hydrateTeam(…)`: the team of a unit and its manager.
    fn team(&self, unit: &Unit<'_>, claims: &Claims) -> Result<Object, Thrown> {
        let metas = self.database.manager()?.get_repository(TEAM_META)?;
        let criteria = php_array![
            "orgUnitId" => unit.id,
            "managerEmail" => unit.manager_email,
        ];
        let found = run_now(metas.find_one_by(&criteria, None))?;
        let known = match &found {
            Some(meta) => related(meta, "team")?,
            None => None,
        };
        let name = Value::from(team_name(unit));
        let team = if let Some(team) = known {
            write(&team, "name", name)?;
            team
        } else {
            let team = construct(TEAM, &[name])?;
            self.store(&team)?;
            team
        };
        let meta = match found {
            Some(meta) => meta,
            None => construct(TEAM_META, &[])?,
        };
        write(&meta, "team", Value::Object(team.clone()))?;
        set_values(&meta, claims, unit)?;
        self.store(&team)?;
        self.store(&meta)?;
        Ok(team)
    }

    /// `hydrateTeamLead($samlDto)`: the manager, who gets an account if there
    /// is none. Those at the top have no manager.
    fn manager(&self, claims: &Claims) -> Result<Option<Object>, Thrown> {
        let email = &claims.manager_email;
        if email.is_empty() {
            return Ok(None);
        }
        if let Some(user) = self.find_user(email)? {
            return Ok(Some(user));
        }
        // The address is the name of the user, so it cannot be cut.
        let length = email.chars().count();
        if length > USERNAME_LENGTH {
            return Err(refused(format!(
                "Manager email \"{email}\" ({length} chars) exceeds Kimai's {USERNAME_LENGTH}-character \
                 username limit; cannot create team lead user."
            )));
        }
        let user = self.users.create()?;
        write(&user, "username", email.as_str().into())?;
        write(&user, "email", email.as_str().into())?;
        let alias = truncate(&claims.manager_name, ALIAS_LENGTH);
        write(&user, "alias", alias.into())?;
        add_role(&user, ROLE_TEAMLEAD)?;
        // This also sets a password that nobody knows.
        set_auth(&user, AUTH)?;
        self.users.save(&user).map_err(SaveError::into_thrown)?;
        Ok(Some(user))
    }

    /// `hydrateTeamLeadForTeam($team, $teamLeadUser)`: a team has one leader.
    fn set_lead(&self, team: &Object, user: &Object) -> Result<(), Thrown> {
        let username = read_text(user, "username")?;
        for lead in leads(team)? {
            if read_text(&lead, "username")? == username {
                continue;
            }
            team::remove_user(team, &lead)?;
            if !leads_a_team(&lead)? {
                remove_role(&lead, ROLE_TEAMLEAD)?;
                self.users.save(&lead).map_err(SaveError::into_thrown)?;
            }
        }
        team::add_teamlead(team, user)?;
        self.store(team)
    }

    /// `findUserByEmail($email)`.
    pub(crate) fn find_user(&self, email: &str) -> Result<Option<Object>, Thrown> {
        let users = self.database.manager()?.get_repository(USER)?;
        run_now(users.find_one_by(&php_array!["email" => email], None))
    }

    /// `saveTeam($team)` and `saveAakSamlTeamMeta($meta)`.
    fn store(&self, entity: &Object) -> Result<(), Thrown> {
        let manager = self.database.manager()?;
        manager.persist(entity)?;
        run_now(manager.flush())
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{Unit, team_name};

    #[rstest]
    #[case::manager("ITK", "a@example.com", "ITK (7, a@example.com)")]
    #[case::no_manager("ITK", "", "ITK (7)")]
    #[case::no_name("", "", "(7)")]
    #[case::long(
        &"æ".repeat(120),
        "a@example.com",
        &format!("{} (7, a@example.com)", "æ".repeat(81))
    )]
    fn names_of_teams(#[case] name: &str, #[case] email: &str, #[case] expected: &str) {
        let unit = Unit {
            id: 7,
            name,
            manager_email: email,
            manager_name: "",
        };
        assert_eq!(team_name(&unit), expected);
    }
}
