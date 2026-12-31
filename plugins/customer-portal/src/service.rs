//! `Service/ManageService.php` and `hasAccess()` of `Service/ViewService.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text, write};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::security::{client_limiter, password_hashers};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::hash::{self, Output};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_password_hasher::hasher::password_hasher_factory_interface::{
    HasherSubject, PasswordHasherFactoryInterface as _,
};

use crate::entity::has_password;
use crate::form::KEEP_PASSWORD;
use crate::repository::find_by_key;

/// The number of random bytes in a key, which has 20 characters.
const KEY_BYTES: i64 = 10;
const MAX_ATTEMPTS: usize = 50;
/// The number of wrong passwords of one address in an hour.
const MAX_PASSWORDS: i64 = 10;

fn hash(password: &str) -> Result<String, Thrown> {
    // The hashers of the users and of the portals have the same algorithm.
    let hash = password_hashers()
        .get_password_hasher(HasherSubject::name(USER))
        .and_then(|hasher| hasher.hash(password, None));
    hash.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))
}

/// `create($sharedPortal, $password)`: the portal gets a new key.
pub(crate) fn create(
    database: &RequestDatabase,
    portal: &Object,
    password: &str,
) -> Result<(), Thrown> {
    for _ in 0..MAX_ATTEMPTS {
        let key = String::from_utf8_lossy(&bin2hex(&random_bytes(KEY_BYTES)?)).into_owned();
        if find_by_key(database, &key)?.is_none() {
            write(portal, "shareKey", key.into())?;
            return update(database, portal, password);
        }
    }
    let message = "Could not create unique share key";
    Err(Thrown::new("RuntimeException", message, 0))
}

/// `update($sharedProjectTimesheet, $newPassword)`.
pub(crate) fn update(
    database: &RequestDatabase,
    portal: &Object,
    password: &str,
) -> Result<(), Thrown> {
    if password.is_empty() {
        write(portal, "password", Value::Null)?;
    } else if password != KEEP_PASSWORD {
        write(portal, "password", hash(password)?.into())?;
    } else if !has_password(portal)? {
        write(portal, "password", Value::Null)?;
    }
    database.store(portal)
}

/// `hasAccess($sharedProject, $givenPassword, $request)`: the portal has no
/// password, or the guest knows it. The session remembers that.
pub(crate) fn has_access(
    services: &Services,
    request: &RequestHandle,
    portal: &Object,
    password: Option<&str>,
) -> Result<bool, Throwable> {
    // An empty password refuses each guest, as in PHP.
    if read(portal, "password").map_err(throwable)?.is_null() {
        return Ok(true);
    }
    let text = |name| read_text(portal, name).map_err(throwable);
    let hashed = text("password")?;
    // The key has the password, so a new password ends the access.
    let digest = hash::hash(b"sha256", hashed.as_bytes(), Output::Hex).map_err(throwable)?;
    let key = format!(
        "spt-authed-{}-{}-{}",
        id(portal).map_err(throwable)?,
        text("shareKey")?,
        digest.to_string_lossy()
    );
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    if session.has(&key).map_err(throwable)? {
        return Ok(true);
    }
    let data = &services.config().data_dir;
    let limiter = client_limiter(data, "customer_portal", MAX_PASSWORDS, Some(request))?;
    if !limiter.consume(1).map_err(throwable)?.is_accepted() {
        return Ok(false);
    }
    let Some(password) = password.filter(|password| !password.is_empty()) else {
        return Ok(false);
    };
    let is_same = password_hashers()
        .get_password_hasher(HasherSubject::name(USER))
        .and_then(|hasher| hasher.verify(&hashed, password, None))
        .map_err(throwable)?;
    if is_same {
        limiter.reset().map_err(throwable)?;
        session.set(&key, true.into()).map_err(throwable)?;
    }
    Ok(is_same)
}
