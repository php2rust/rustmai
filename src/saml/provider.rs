//! `src/Saml/SamlProvider.php`: the user for a sign-in, who gets the values of
//! the identity provider.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::{Call, invoke};
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::exception::Class;
use symfony_security_core::user::UserRef;

use super::toolkit::is_empty;
use crate::configuration::SystemConfiguration;
use crate::controller::locale;
use crate::doctrine::entity::{id_of, read, read_text, text};
use crate::repository::user::find_by_identifier;
use crate::services::Services;
use crate::user::User;
use crate::user::entity::{add_role, set_roles};
use crate::user::external::{
    AUTH_SAML, has_setter, map_attribute, sanitize, sanitize_email, set_auth, store,
};

/// The class of an error that is not an `\Exception`: it stops the request.
const TYPE_ERROR: &str = "TypeError";

/// `SamlLoginAttributes`.
#[derive(Clone, Debug)]
pub(super) struct LoginAttributes {
    /// `getUserIdentifier()`.
    pub identifier: String,
    pub attributes: Vec<(String, Vec<String>)>,
}

impl LoginAttributes {
    fn get(&self, name: &str) -> Option<&Vec<String>> {
        let mut attributes = self.attributes.iter();
        let found = attributes.find(|(attribute, _)| attribute == name);
        found.map(|(_, values)| values)
    }
}

/// `SamlProvider`.
pub(super) struct SamlProvider(pub(super) Arc<Services>);

/// An error of another part of the program.
fn failed(error: &Throwable) -> Error {
    Error::thrown(Thrown::new("RuntimeException", error.to_string(), 0))
}

impl SamlProvider {
    /// `findUser($token)`: the stored user. An unknown one is made.
    ///
    /// # Errors
    ///
    /// The name is almost that of another user, or the values do not fit.
    pub(super) fn find_user(&self, login: &LoginAttributes) -> Result<UserRef, Error> {
        let services = &self.0;
        let manager = services.database.manager().map_err(Error::thrown)?;
        let name = &login.identifier;
        let found = find_by_identifier(manager, name).map_err(Error::thrown)?;
        if let Some(user) = &found
            && !is_same_identity(user, name).map_err(Error::thrown)?
        {
            // The database takes two names for the same if only their accents
            // are different.
            tracing::warn!("Rejected SAML login \"{name}\", it does not exactly match a user");
            let message =
                format!("SAML identifier \"{name}\" does not exactly match an existing user");
            return Err(Error::new(Class::Authentication, message));
        }

        let request = services.request_stack.get_main_request();
        let request =
            request.ok_or_else(|| Error::php("LogicException", "There is no request."))?;
        let guest = User::guest(&locale(&request));
        let service = services
            .user_service(&request, &guest)
            .map_err(|error| failed(&error))?;
        let user = match found {
            Some(user) => Ok(user),
            None => service.create(),
        };
        let user = user.map_err(Error::thrown)?;
        let hydrated = hydrate(&services.configuration, &user, login).and_then(|previous| {
            // A wrong value does not stop the sign-in.
            sanitize(service.validator(), &user)?;
            match previous {
                Some(email) => sanitize_email(service.validator(), &user, &email),
                None => Ok(()),
            }
        });
        if let Err(thrown) = hydrated {
            if thrown.class == TYPE_ERROR {
                return Err(Error::thrown(thrown));
            }
            let reason = thrown.message.to_string_lossy();
            tracing::error!("Failed creating or hydrating SAML user \"{name}\": {reason}");
            let message = format!("Failed creating or hydrating user \"{name}\": {reason}");
            return Err(Error::new(Class::Authentication, message));
        }
        store(&service, &services.configuration, &user, "SAML")
    }
}

/// `isSameIdentity($user, $identifier)`: only the case of ASCII letters can be
/// different.
fn is_same_identity(user: &Object, identifier: &str) -> Result<bool, Thrown> {
    let names = [read_text(user, "username")?, read_text(user, "email")?];
    let is_same = |name: &String| !name.is_empty() && name.eq_ignore_ascii_case(identifier);
    Ok(names.iter().any(is_same))
}

/// The two texts of each pair in a list of the settings.
fn pairs(configuration: &SystemConfiguration, name: &str) -> Vec<(String, String)> {
    let list = configuration.find_array(name);
    let pairs = list.values().filter_map(|pair| {
        let get = |name: &str| pair.as_array()?.get(&Key::from(name)).and_then(text);
        Some((get("saml")?, get("kimai")?))
    });
    pairs.collect()
}

/// `hydrateUser($user, $token)`: the result is the address that a stored user
/// had before.
fn hydrate(
    configuration: &SystemConfiguration,
    user: &Object,
    login: &LoginAttributes,
) -> Result<Option<String>, Thrown> {
    let previous = match id_of(user)? {
        Some(_) => text(&read(user, "email")?),
        None => None,
    };
    let group_attribute = text(&configuration.find("saml.roles.attribute"));
    let groups = group_attribute
        .filter(|name| !is_empty(name))
        .and_then(|name| login.get(&name));
    if let Some(groups) = groups {
        let mapping = pairs(configuration, "saml.roles.mapping");
        let role = |group: &String| {
            // The last pair for a group wins.
            let found = mapping.iter().rfind(|(name, _)| name == group);
            found.map(|(_, role)| role.as_str())
        };
        let roles = groups.iter().filter_map(role);
        if configuration.find("saml.roles.resetOnLogin").is_truthy() {
            let roles = roles.map(Value::from);
            set_roles(user, &Value::Array(PhpArray::list(roles)))?;
        } else {
            for role in roles {
                add_role(user, role)?;
            }
        }
    }

    for (attribute, field) in pairs(configuration, "saml.mapping") {
        let Some(value) = property_value(login, &attribute)? else {
            continue;
        };
        let mut letters = field.chars();
        let first = letters.next().map(|letter| letter.to_ascii_uppercase());
        let setter: String = "set".chars().chain(first).chain(letters).collect();
        if !has_setter(&setter) {
            return Err(runtime_error(format!(
                "Invalid SAML mapping field: {field}"
            )));
        }
        map_attribute(user, &setter, &Value::from(value))?;
    }

    let name = Value::from(login.identifier.as_str());
    invoke(user, "setUserIdentifier", Call::with(&[name]))?;
    // A user from another system has no valid local password after this call.
    set_auth(user, AUTH_SAML)?;
    Ok(previous)
}

fn runtime_error(message: String) -> Thrown {
    Thrown::new("RuntimeException", message, 0)
}

/// `getPropertyValue($token, $attribute)`: `$name` stands for the first value
/// of an attribute, `$$name` for one that can be missing. Other words stay.
fn property_value(login: &LoginAttributes, template: &str) -> Result<Option<String>, Thrown> {
    let mut results = Vec::new();
    for word in template.split(' ').filter(|word| !is_empty(word.trim())) {
        let Some(name) = word.strip_prefix('$') else {
            results.push(word);
            continue;
        };
        let (name, is_optional) = match name.strip_prefix('$') {
            Some(name) => (name, true),
            None => (name, false),
        };
        match login.get(name) {
            Some(values) => results.extend(values.first().map(String::as_str)),
            None if is_optional => {}
            None => {
                let message = format!("Missing SAML attribute in response: {name}");
                return Err(runtime_error(message));
            }
        }
    }
    Ok((!results.is_empty()).then(|| results.join(" ")))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{LoginAttributes, property_value};

    #[rstest]
    #[case::one("$Email", Ok(Some("a@example.com")))]
    #[case::several("$First  $Last", Ok(Some("Ada Lovelace")))]
    #[case::words("Dr. $Last", Ok(Some("Dr. Lovelace")))]
    #[case::optional("$$Title $Last", Ok(Some("Lovelace")))]
    #[case::only_optional("$$Title", Ok(None))]
    #[case::without_a_value("$Empty", Ok(None))]
    #[case::missing("$Title", Err("Missing SAML attribute in response: Title"))]
    fn value_of_an_attribute(#[case] template: &str, #[case] expected: Result<Option<&str>, &str>) {
        let attribute = |name: &str, values: &[&str]| {
            let values = values.iter().map(|&value| value.to_owned());
            (name.to_owned(), values.collect())
        };
        let login = LoginAttributes {
            identifier: "ada".to_owned(),
            attributes: vec![
                attribute("Email", &["a@example.com", "b@example.com"]),
                attribute("First", &["Ada"]),
                attribute("Last", &["Lovelace"]),
                attribute("Empty", &[]),
            ],
        };
        let value = property_value(&login, template);
        let value = value.map_err(|thrown| thrown.message.to_string_lossy().into_owned());
        let expected = expected.map(|value| value.map(str::to_owned));
        assert_eq!(value, expected.map_err(str::to_owned));
    }
}
