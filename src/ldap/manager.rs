//! `src/Ldap/LdapManager.php` and `src/Ldap/LdapDriver.php`: finds the users
//! in the directory and brings their attributes and roles.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_ldap::ldap_interface::{ESCAPE_FILTER, escape};

use super::connection::{Connection, Entry};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{read, read_text, text, write};
use crate::doctrine::mapping::USER;
use crate::role::available_names;
use crate::user::entity::{set_preference, set_roles};
use crate::user::external::{AUTH_LDAP, map_attribute, set_auth};

/// The preference with the distinguished name of the user.
const PREFERENCE_DN: &str = "ldap_dn";
/// All attributes of an entry: the operational ones and those of the user.
const ALL_ATTRIBUTES: [&str; 2] = ["+", "*"];

/// Why the directory gives no user.
#[derive(Debug)]
pub enum LdapFailure {
    /// `LdapDriverException`.
    Driver(String),
    Other(Thrown),
}

impl From<Thrown> for LdapFailure {
    fn from(thrown: Thrown) -> Self {
        Self::Other(thrown)
    }
}

impl LdapFailure {
    fn driver(message: impl Into<String>) -> Self {
        Self::Driver(message.into())
    }

    /// The exception.
    pub fn into_thrown(self) -> Thrown {
        match self {
            Self::Driver(message) => Thrown::new("App\\Ldap\\LdapDriverException", message, 0),
            Self::Other(thrown) => thrown,
        }
    }
}

/// `LdapManager`, for one request.
pub struct LdapManager {
    connection: Mutex<Connection>,
    configuration: SystemConfiguration,
    database: Arc<RequestDatabase>,
}

impl fmt::Debug for LdapManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LdapManager").finish_non_exhaustive()
    }
}

/// A setting as text; none for one that is not set.
fn setting(settings: &PhpArray, name: &str) -> Option<String> {
    settings.get(&Key::from(name)).and_then(text)
}

/// The two values of each pair in a list of the settings.
fn pairs(settings: &PhpArray, list: &str, names: [&str; 2]) -> Vec<[String; 2]> {
    let list = settings.get(&Key::from(list)).and_then(Value::as_array);
    let pair = |pair: &Value| {
        let pair = pair.as_array()?;
        Some([setting(pair, names[0])?, setting(pair, names[1])?])
    };
    list.map_or_default(|list| list.values().filter_map(pair).collect())
}

/// `ldap_escape($value, '', LDAP_ESCAPE_FILTER)`.
fn escaped(value: &str) -> String {
    escape(value, "", ESCAPE_FILTER)
}

/// `slugify($role)`: the name of a group as the end of the name of a role.
fn slug(group: &str) -> String {
    let is_word = |character: char| character.is_ascii_alphanumeric() || character == '_';
    let words = group.split(|character| !is_word(character));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join("_").trim_matches('_').to_ascii_uppercase()
}

impl LdapManager {
    /// The manager with the settings of the installation.
    pub fn new(configuration: SystemConfiguration, database: Arc<RequestDatabase>) -> Self {
        let connection = Connection::new(&configuration.find_array("ldap.connection"));
        Self {
            connection: Mutex::new(connection),
            configuration,
            database,
        }
    }

    /// `LdapDriver::search($baseDn, $filter, $attributes)`.
    fn search(
        &self,
        base: &str,
        filter: &str,
        attribute: Option<&str>,
    ) -> Result<Vec<Entry>, LdapFailure> {
        let attributes = attribute.into_iter().chain(ALL_ATTRIBUTES);
        let attributes: Vec<_> = attributes.map(str::to_owned).collect();
        tracing::debug!("ldap_search({base}, {filter}, {attributes:?})");
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let found = connection
            .bind()
            .and_then(|()| connection.search(base, filter, &attributes));
        found.map_err(|error| {
            tracing::error!("Failed to search LDAP: {error}");
            LdapFailure::driver("An error occurred with the search operation.")
        })
    }

    /// `bind($dn, $password)`: tells if the directory takes the password.
    pub fn is_password_of(&self, username: &str, password: &str) -> bool {
        tracing::debug!("ldap_bind({username}, ****)");
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match connection.bind_user(username, password) {
            Ok(()) => true,
            Err(error) => {
                let error = error.to_string();
                // `SanitizingException`.
                let error = if password.is_empty() {
                    error
                } else {
                    error.replace(password, "****")
                };
                tracing::error!("Failed binding to LDAP at {username}: {error}");
                false
            }
        }
    }

    /// `findUserEntry($username)`.
    ///
    /// # Errors
    ///
    /// The directory does not answer, or it has more than one such user.
    pub fn find_entry(&self, username: &str) -> Result<Option<Entry>, LdapFailure> {
        let settings = self.configuration.find_array("ldap.user");
        let get = |name: &str| setting(&settings, name).unwrap_or_default();
        let filter = format!(
            "(&{}({}={}))",
            get("filter"),
            get("usernameAttribute"),
            escaped(username)
        );
        self.single(&get("baseDn"), &filter)
    }

    /// The only entry that a search finds.
    fn single(&self, base: &str, filter: &str) -> Result<Option<Entry>, LdapFailure> {
        let mut entries = self.search(base, filter, None)?;
        if entries.len() > 1 {
            let message = "This search must only return a single user";
            return Err(LdapFailure::driver(message));
        }
        Ok(entries.pop())
    }

    /// `findUserByUsername($username)`, for an entry that is there: a user that
    /// is not stored. The password is not checked at this time, so the user
    /// gets no default settings.
    ///
    /// # Errors
    ///
    /// The attributes do not fit a user.
    pub fn new_user(&self, entry: &Entry) -> Result<Object, LdapFailure> {
        let user = construct(USER, &[])?;
        // The user checker comes before the check of the password.
        write(&user, "enabled", Value::Bool(true))?;
        self.hydrate(&user, entry)?;
        Ok(user)
    }

    /// `updateUser($user)`: the user gets the attributes and the roles that are
    /// in the directory now.
    ///
    /// # Errors
    ///
    /// The directory does not know the user, or the attributes do not fit.
    pub fn update(&self, user: &Object) -> Result<(), LdapFailure> {
        let username = read_text(user, "username")?;
        let Some(entry) = self.find_entry(&username)? else {
            let message = format!("Failed fetching user DN for {username}");
            return Err(LdapFailure::driver(message));
        };
        set_preference(user, PREFERENCE_DN, Some(&entry.dn))?;

        let filter = self.configuration.find("ldap.user.attributesFilter");
        let Some(entry) = self.single(&entry.dn, &text(&filter).unwrap_or_default())? else {
            return Ok(());
        };
        self.hydrate(user, &entry)?;

        let settings = self.configuration.find_array("ldap.role");
        let Some(base) = setting(&settings, "baseDn") else {
            return Ok(());
        };
        let get = |name: &str| setting(&settings, name).unwrap_or_default();
        let member = entry.attributes.get(&get("usernameAttribute"));
        let member = member.and_then(|values| values.first());
        let member = member.map_or(entry.dn, |value| value.to_string_lossy().into_owned());
        let name = get("nameAttribute");
        let filter = format!(
            "(&{}({}={}))",
            get("filter"),
            get("userDnAttribute"),
            escaped(&member)
        );
        let groups = self.search(&base, &filter, Some(&name))?;
        self.hydrate_roles(user, &groups, &name, &settings)
    }

    /// `hydrateUser($user, $ldapEntry)`.
    fn hydrate(&self, user: &Object, entry: &Entry) -> Result<(), LdapFailure> {
        const USERNAME_SETTER: &str = "setUserIdentifier";
        let settings = self.configuration.find_array("ldap.user");
        let username = setting(&settings, "usernameAttribute").unwrap_or_default();
        let mut mapping = vec![[username, USERNAME_SETTER.to_owned()]];
        mapping.extend(pairs(&settings, "attributes", ["ldap_attr", "user_method"]));

        let mut has_username = false;
        for [attribute, setter] in mapping {
            let Some(values) = entry.attributes.get(&attribute) else {
                continue;
            };
            // The name of the setter in Kimai 2.0.
            let setter = match setter.as_str() {
                "setUsername" => USERNAME_SETTER,
                setter => setter,
            };
            has_username |= setter == USERNAME_SETTER;
            let value = match values.as_slice() {
                [value] => Value::String(PhpString::clone(value)),
                [value, ..] if setter == "setEmail" => Value::String(PhpString::clone(value)),
                values => {
                    let values = values.iter().cloned().map(Value::String);
                    Value::Array(PhpArray::list(values))
                }
            };
            map_attribute(user, setter, &value)?;
        }
        if !has_username {
            return Err(LdapFailure::driver("Missing username in LDAP hydration"));
        }

        if read(user, "email")?.is_null() {
            write(user, "email", read(user, "username")?)?;
        }
        set_auth(user, AUTH_LDAP)?;
        set_preference(user, PREFERENCE_DN, Some(&entry.dn))?;
        Ok(())
    }

    /// `hydrateRoles($user, $entries)`: the roles of the groups, and no others.
    fn hydrate_roles(
        &self,
        user: &Object,
        groups: &[Entry],
        name_attribute: &str,
        settings: &PhpArray,
    ) -> Result<(), LdapFailure> {
        let mapping = pairs(settings, "groups", ["ldap_value", "role"]);
        let known = available_names(self.database.manager()?)?;
        let mut roles = Vec::new();
        for group in groups {
            let Some(name) = group.attributes.get(name_attribute).and_then(|n| n.first()) else {
                continue;
            };
            let mut name = name.to_string_lossy().into_owned();
            let mut is_mapped = false;
            for [group, role] in &mapping {
                if name == *group {
                    name.clone_from(role);
                    is_mapped = true;
                }
            }
            if !is_mapped {
                name = format!("ROLE_{}", slug(&name));
            }
            if known.contains(&name) {
                roles.push(Value::from(name));
            }
        }
        set_roles(user, &Value::Array(PhpArray::list(roles)))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::slug;

    #[rstest]
    #[case::words("Time tracking, admins", "TIME_TRACKING_ADMINS")]
    #[case::ends("_-admin-_", "ADMIN")]
    #[case::other_letters("Büro", "B_RO")]
    fn slug_of_a_group(#[case] group: &str, #[case] expected: &str) {
        assert_eq!(slug(group), expected);
    }
}
