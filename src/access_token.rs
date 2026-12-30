//! `src/Entity/AccessToken.php`, `src/Repository/AccessTokenRepository.php` and
//! `src/Model/AppConnectPayload.php`: the tokens for the API.

use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::{construct, register_method, void_method};
use php2rs_doctrine_orm::run_now::run_now;
use serde_json::json;

use crate::doctrine::entity::{id, text, write};
use crate::doctrine::mapping::ACCESS_TOKEN;
use crate::doctrine::methods::{argument_error, getter, setter};

/// `AccessToken::TOKEN_PREFIX`.
const PREFIX: &str = "kimai_";
/// The class of the dates of a token.
const IMMUTABLE: &str = "DateTimeImmutable";
/// The characters after the prefix.
const LENGTH: usize = 25;

/// Declares the methods of the entity.
pub fn register() {
    let constructor = void_method(|this, call| {
        let token = text(&call.argument(1)).unwrap_or_default();
        write(this, "user", call.argument(0))?;
        write(this, "token", hash_of(&token)?.into())?;
        write(this, "plainToken", token.into())
    });
    register_method(ACCESS_TOKEN, "__construct", constructor);
    for (name, property) in [
        ("getId", "id"),
        ("getUser", "user"),
        ("getName", "name"),
        ("getLastUsage", "lastUsage"),
        ("getTokenHash", "token"),
        ("getPlainToken", "plainToken"),
        ("getExpiresAt", "expiresAt"),
    ] {
        getter(ACCESS_TOKEN, name, property);
    }
    for (name, property) in [("setName", "name"), ("setLastUsage", "lastUsage")] {
        setter(ACCESS_TOKEN, name, property);
    }
    let set_expires_at = void_method(|this, call| set_expires_at(this, call.argument(0)));
    register_method(ACCESS_TOKEN, "setExpiresAt", set_expires_at);
}

/// `setExpiresAt($expiresAt)`. The property accessor converts a `DateTime`
/// after this method refused it.
fn set_expires_at(token: &Object, date: Value) -> Result<(), Thrown> {
    let class = date.as_object().map(|date| date.class());
    if let Some(class) = class.filter(|class| *class != IMMUTABLE) {
        let (method, expected) = ("setExpiresAt", "?DateTimeImmutable");
        return Err(argument_error(
            ACCESS_TOKEN,
            method,
            "expiresAt",
            expected,
            class,
        ));
    }
    write(token, "expiresAt", date)
}

/// `hashToken($token)`: only this hash is stored. A token has a random value,
/// so a fast hash without a salt is safe.
///
/// # Errors
///
/// The hash is not available.
pub fn hash_of(token: &str) -> Result<PhpString, Thrown> {
    hash(b"sha256", token.as_bytes(), Output::Hex)
}

/// `new AccessToken($user, AccessToken::generateToken())`.
///
/// # Errors
///
/// The system gives no random bytes.
pub fn new(user: &Object) -> Result<Object, Thrown> {
    let mut random = bin2hex(&random_bytes(13)?);
    random.truncate(LENGTH);
    let token = format!("{PREFIX}{}", String::from_utf8_lossy(&random));
    construct(
        ACCESS_TOKEN,
        &[Value::Object(user.clone()), Value::from(token)],
    )
}

/// `findForUser($user)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_for_user(manager: &EntityManager, user: &Object) -> Result<Vec<Object>, Thrown> {
    let repository = manager.get_repository(ACCESS_TOKEN)?;
    let criteria = php_array!["user" => id(user)?];
    run_now(repository.find_by(&criteria, None, None, None))
}

/// `AppConnectPayload`: what an app for a telephone reads from the QR code.
/// The names and the type are a contract with these apps.
pub fn connect_payload(url: &str, token: &str) -> String {
    json!({
        "type": "kimai",
        "version": 1,
        "url": url.trim_end_matches('/'),
        "token": token,
    })
    .to_string()
}
