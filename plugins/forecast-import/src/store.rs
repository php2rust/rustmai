//! `Import/SnapshotStore.php` and `Import/TokenVault.php`: the data of the
//! last request to Forecast, and the token for the next one.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use blake2::Blake2bMac;
use blake2::digest::consts::U32;
use blake2::digest::{KeyInit as _, Mac as _};
use crypto_secretbox::aead::Aead as _;
use crypto_secretbox::{KeyInit as _, Nonce, XSalsa20Poly1305};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read_text, write};
use kimai_rs::repository::objects;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::json::{JSON_UNESCAPED_UNICODE, decode_assoc, encode};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use sha2::{Digest as _, Sha256};

use crate::client::{Credentials, Stop};
use crate::data::ForecastData;
use crate::entity::{SNAPSHOT, TOKEN, now};

/// `CONTEXT`: what the key is for.
const CONTEXT: &[u8] = b"kimai-forecast-import-token-v1";
/// `SODIUM_CRYPTO_SECRETBOX_NONCEBYTES`.
const NONCE_LENGTH: usize = 24;
const RANDOM_BYTES: i64 = 24;
/// The greatest depth of the JSON data.
const DEPTH: usize = 512;

/// The newest row of a class.
fn latest(database: &RequestDatabase, class: &str) -> Result<Option<Object>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["one".into()])?
        .from(class, "one", None)?
        .order_by("one.id", Some("DESC".into()))?
        .set_max_results(Some(1))?;
    Ok(objects(&builder)?.pop())
}

/// Deletes all rows of a class.
fn clear(database: &RequestDatabase, class: &str) -> Result<(), Thrown> {
    let query = format!("DELETE FROM {class} one");
    let query = database.manager()?.create_query(&query);
    run_now(query.execute(None, None)).map(drop)
}

/// Stores this entity in place of all others of its class.
fn replace(database: &RequestDatabase, class: &str, entity: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    run_now(manager.begin_transaction())?;
    let result = clear(database, class).and_then(|()| database.store(entity));
    match result {
        Ok(()) => run_now(manager.commit()),
        Err(error) => {
            run_now(manager.rollback())?;
            Err(error)
        }
    }
}

/// `latest()->getData()`: what Forecast sent for the last request.
pub(crate) fn data(database: &RequestDatabase) -> Result<Option<ForecastData>, Stop> {
    let Some(snapshot) = latest(database, SNAPSHOT)? else {
        return Ok(None);
    };
    let payload = read_text(&snapshot, "payload")?;
    let stored = decode_assoc(payload.as_bytes(), DEPTH, false);
    let stored = stored.map_err(|_| Thrown::new("JsonException", "Syntax error", 4))?;
    let stored = stored.as_array().cloned().unwrap_or_else(PhpArray::new);
    ForecastData::from_stored(&stored).map(Some)
}

/// `replace($data)`.
pub(crate) fn store_data(database: &RequestDatabase, data: &ForecastData) -> Result<(), Thrown> {
    let stored = Value::Array(data.to_stored());
    let json = encode(&stored, JSON_UNESCAPED_UNICODE, DEPTH).ok();
    let json = json.and_then(|encoded| encoded.json).ok_or_else(|| {
        Thrown::new(
            "JsonException",
            "The data of Forecast is not valid JSON.",
            0,
        )
    })?;
    let snapshot = construct(SNAPSHOT, &[])?;
    write(&snapshot, "accountId", data.account.as_str().into())?;
    let fetched_at = Value::new_object(data.fetched_at.clone());
    write(&snapshot, "fetchedAt", fetched_at)?;
    write(&snapshot, "payload", json.into())?;
    replace(database, SNAPSHOT, &snapshot)
}

/// The stored token, if there is one. Its text is encrypted.
pub(crate) fn token(database: &RequestDatabase) -> Result<Option<Object>, Thrown> {
    latest(database, TOKEN)
}

pub(crate) fn clear_token(database: &RequestDatabase) -> Result<(), Thrown> {
    clear(database, TOKEN)
}

/// `key()`: the key comes from the secret of the installation.
fn secret_box(services: &Services) -> Result<XSalsa20Poly1305, Thrown> {
    let error = |message: &str| Thrown::new("RuntimeException", message.to_owned(), 0);
    if services.secret().is_empty() {
        return Err(error(
            "There is no APP_SECRET, so a token cannot be saved safely.",
        ));
    }
    let secret = Sha256::digest(services.secret());
    let hash = Blake2bMac::<U32>::new_from_slice(&secret);
    let mut hash = hash.map_err(|_| error("The key has a wrong length."))?;
    hash.update(CONTEXT);
    let key: [u8; 32] = hash.finalize().into_bytes().into();
    Ok(XSalsa20Poly1305::new(&key.into()))
}

/// `save($credentials)`.
pub(crate) fn save_token(services: &Services, credentials: &Credentials) -> Result<(), Thrown> {
    let mut data = random_bytes(RANDOM_BYTES)?;
    let text = credentials.token().as_bytes();
    let encrypted = secret_box(services)?.encrypt(Nonce::from_slice(&data), text);
    let encrypted =
        encrypted.map_err(|_| Thrown::new("SodiumException", "The text is too long.", 0))?;
    data.extend(encrypted);
    let token = construct(TOKEN, &[])?;
    write(&token, "accountId", credentials.account.as_str().into())?;
    write(&token, "encrypted", STANDARD.encode(data).into())?;
    write(&token, "savedAt", now())?;
    replace(&services.database, TOKEN, &token)
}

/// `load()`: nothing if there is no token, or if the secret of the
/// installation is not the same any more.
pub(crate) fn load_token(services: &Services) -> Result<Option<Credentials>, Thrown> {
    let Some(stored) = token(&services.database)? else {
        return Ok(None);
    };
    let Ok(data) = STANDARD.decode(read_text(&stored, "encrypted")?) else {
        return Ok(None);
    };
    let Some((nonce, encrypted)) = data.split_at_checked(NONCE_LENGTH) else {
        return Ok(None);
    };
    let text = secret_box(services)?.decrypt(Nonce::from_slice(nonce), encrypted);
    let text = text.ok().and_then(|text| String::from_utf8(text).ok());
    let account = read_text(&stored, "accountId")?;
    Ok(text.and_then(|text| Credentials::new(&account, &text).ok()))
}
