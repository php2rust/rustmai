//! `Oidc/AccountPolicy.php`: the user of this program who belongs to the
//! token.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::user::roles_of;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::failure::Failure;
use crate::id_token::texts;
use crate::settings::{Settings, item, string, strings};

const USER_ROLE: &str = "ROLE_USER";

/// A result with a reason for the log.
type Checked<T> = Result<T, Failure>;

/// `resolve($claims)`.
///
/// # Errors
///
/// What the database reports.
pub(crate) fn resolve(
    settings: &Settings,
    database: &RequestDatabase,
    claims: &PhpArray,
) -> Result<Checked<Object>, Thrown> {
    let find = |name: &str, array: &PhpArray| {
        let name = string(&item(claims, name)).unwrap_or_default();
        array.get(&Key::from(name.as_str())).cloned()
    };
    let links = match find("iss", &settings.links) {
        Some(Value::Array(links)) => links,
        _ => PhpArray::new(),
    };
    // A link counts more than the address, also if its user cannot sign in.
    let user = match find("sub", &links) {
        Some(Value::Int(id)) if id > 0 => run_now(database.manager()?.find(USER, id.into()))?,
        None if settings.links_by_email => match find_by_email(database, claims, &links)? {
            Ok(user) => Some(user),
            Err(failure) => return Ok(Err(failure)),
        },
        _ => None,
    };
    let Some(user) = user else {
        return Ok(Err(Failure("OIDC account is unavailable.")));
    };
    if !read(&user, "enabled")?.is_truthy() {
        return Ok(Err(Failure("OIDC account is unavailable.")));
    }
    let mut requirements = settings.claim_requirements.iter();
    let is_met = requirements.all(|(name, expected)| {
        let claim = claims.get(name);
        claim.is_some_and(|claim| claim.identical(expected))
    });
    if !is_met {
        return Ok(Err(Failure("OIDC claim requirement was not met.")));
    }
    if !settings.role_map.is_empty() && !has_permitted_roles(settings, claims, &user)? {
        return Ok(Err(Failure("OIDC role requirement was not met.")));
    }
    Ok(Ok(user))
}

/// The provider permits each role that the user has here.
fn has_permitted_roles(
    settings: &Settings,
    claims: &PhpArray,
    user: &Object,
) -> Result<bool, Thrown> {
    let claim = item(claims, &settings.role_claim);
    let values = texts(&claim).into_iter();
    let permitted = values.filter_map(|value| {
        let roles = settings.role_map.get(&Key::from(value.as_str()));
        roles.and_then(strings)
    });
    let permitted: Vec<_> = permitted.flatten().collect();
    let roles = roles_of(user)?;
    let mut roles = roles.iter().filter(|role| *role != USER_ROLE);
    Ok(!permitted.is_empty() && roles.all(|role| permitted.contains(role)))
}

/// `findByVerifiedEmail($claims, $links)`.
fn find_by_email(
    database: &RequestDatabase,
    claims: &PhpArray,
    links: &PhpArray,
) -> Result<Checked<Object>, Thrown> {
    let is_address = |email: &String| {
        let address = filter_var(&email.as_str().into(), FILTER_VALIDATE_EMAIL, &Value::Null);
        address.is_ok_and(|address| address != Value::Bool(false))
    };
    let Some(email) = string(&item(claims, "email")).filter(is_address) else {
        return Ok(Err(Failure("ID token is missing a valid email address.")));
    };
    if item(claims, "email_verified") != Value::Bool(true) {
        return Ok(Err(Failure("ID token email is not verified.")));
    }
    let repository = database.manager()?.get_repository(USER)?;
    let criteria = php_array!["email" => email.as_str()];
    let users = run_now(repository.find_by(&criteria, None, Some(2), None))?;
    // The database also finds addresses that are only almost the same.
    let is_free = |user: &Object| -> Result<bool, Thrown> {
        let id = Value::Int(id(user)?);
        let is_linked = links.values().any(|link| link.identical(&id));
        Ok(!is_linked && read_text(user, "email")? == email)
    };
    if let [user] = users.as_slice()
        && is_free(user)?
    {
        return Ok(Ok(user.clone()));
    }
    Ok(Err(Failure(
        "No unique eligible Kimai account matches the verified email.",
    )))
}
