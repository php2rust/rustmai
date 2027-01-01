//! The authorization server: `OAuth/Server/AuthorizationServerFactory.php`,
//! `OAuth/Repository/` and the parts of `league/oauth2-server` (MIT, © Alex
//! Bilbie) that the plugin uses.

mod authorize;
pub(crate) mod controller;
mod error;
mod grant;
mod redirect_uri;

use std::env;
use std::fs::{File, metadata};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use rsa::PrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey as _;
use rsa::pkcs8::DecodePrivateKey as _;

use self::error::{Failure, OAuthError};
use crate::entity::texts;
use crate::{crypt, store};

/// The names of the grants.
const CODE_GRANT: &str = "authorization_code";
const REFRESH_GRANT: &str = "refresh_token";

/// How long a code and the tokens are valid.
const CODE_LIFETIME: &str = "+5 minutes";
const ACCESS_LIFETIME: &str = "+1 hour";
const REFRESH_LIFETIME: &str = "+30 days";

/// The fewest bytes of an encryption key.
const KEY_LENGTH: usize = 32;
/// The random bytes of a code and of a token.
const RANDOM_LENGTH: i64 = 40;

/// The directory of the key files next to that with the data, if the
/// environment names no other.
const KEY_DIRECTORY: &str = "oauth/mcp";

/// `%mcp.oauth.key_path%`.
pub(crate) fn key_directory(services: &Services) -> PathBuf {
    let path = env::var("MCP_OAUTH_KEY_PATH").unwrap_or_default();
    match path.trim() {
        "" => services.config().data_dir.with_file_name(KEY_DIRECTORY),
        path => path.into(),
    }
}

fn runtime_error(message: impl Into<String>) -> Thrown {
    Thrown::new("RuntimeException", message.into(), 0)
}

/// `AuthorizationServer`: what the grants need.
struct Server<'a> {
    database: &'a RequestDatabase,
    /// The password for codes and refresh tokens.
    password: String,
}

impl<'a> Server<'a> {
    /// `AuthorizationServerFactory::create()`. The server signs nothing with
    /// the private key, but it refuses to work without a valid one.
    fn create(services: &'a Services) -> Result<Self, Thrown> {
        check_private_key(&key_directory(services))?;
        let password = env::var("MCP_OAUTH_ENCRYPTION_KEY").unwrap_or_default();
        let password = password.trim();
        if password.is_empty() {
            return Err(runtime_error(
                "MCP_OAUTH_ENCRYPTION_KEY is not configured. Generate one with: bin/console \
                 kimai:mcp:oauth:generate-keys --with-encryption-key",
            ));
        }
        let key = STANDARD.decode(password).unwrap_or_default();
        if key.len() < KEY_LENGTH {
            return Err(runtime_error(
                "MCP_OAUTH_ENCRYPTION_KEY does not look like 32 bytes of base64-encoded entropy. \
                 Regenerate it with: bin/console kimai:mcp:oauth:generate-keys \
                 --with-encryption-key",
            ));
        }
        Ok(Self {
            database: &services.database,
            password: password.to_owned(),
        })
    }

    /// `getClientEntity($clientIdentifier)`.
    fn client(&self, client_id: &str) -> Result<Option<Client>, Thrown> {
        let client = store::client(self.database, client_id)?;
        client.map(Client::new).transpose()
    }
}

/// `new CryptKey('file://' . $path, $passphrase, true)`.
fn check_private_key(directory: &Path) -> Result<(), Thrown> {
    let path = directory.join("private.key");
    let shown = path.display();
    if !metadata(&path).is_ok_and(|file| file.is_file()) {
        return Err(runtime_error(format!(
            "OAuth private key not found at \"{shown}\". Run: bin/console \
             kimai:mcp:oauth:generate-keys"
        )));
    }
    let key = File::open(&path).and_then(std::io::read_to_string);
    let key = key.map_err(|_| {
        runtime_error(format!(
            "OAuth private key at \"{shown}\" is not readable by the web server user. Check file \
             permissions (expected 0600 owned by the web user)."
        ))
    })?;
    let passphrase = env::var("MCP_OAUTH_PRIVATE_KEY_PASSPHRASE").unwrap_or_default();
    let is_valid = if passphrase.is_empty() {
        PrivateKey::from_pkcs8_pem(&key).is_ok() || PrivateKey::from_pkcs1_pem(&key).is_ok()
    } else {
        PrivateKey::from_pkcs8_encrypted_pem(&key, passphrase).is_ok()
    };
    if is_valid {
        Ok(())
    } else {
        Err(Thrown::new("LogicException", "Invalid key supplied", 0))
    }
}

/// `ClientEntity`: a client with its settings.
struct Client {
    entity: Object,
    id: String,
    redirect_uris: Vec<String>,
    allowed_scopes: Vec<String>,
    is_confidential: bool,
}

impl Client {
    fn new(entity: Object) -> Result<Self, Thrown> {
        Ok(Self {
            id: text(&read(&entity, "clientId")?).unwrap_or_default(),
            redirect_uris: texts(&entity, "redirectUris")?,
            allowed_scopes: texts(&entity, "allowedScopes")?,
            is_confidential: read(&entity, "confidential")? == Value::Bool(true),
            entity,
        })
    }

    /// `ScopeRepository::finalizeScopes(…)`: the client can have a list with
    /// the permitted scopes.
    fn permitted(&self, mut scopes: Vec<String>) -> Vec<String> {
        if !self.allowed_scopes.is_empty() {
            scopes.retain(|scope| self.allowed_scopes.contains(scope));
        }
        scopes
    }
}

/// `validateScopes($scopes, $redirectUri)`: the scopes in a text.
fn scopes(text: Option<&str>, redirect_uri: Option<&str>) -> Result<Vec<String>, OAuthError> {
    let scopes = text.unwrap_or_default().split(' ');
    let scopes = scopes.filter(|scope| !scope.is_empty());
    let scopes = scopes.map(|scope| match trim(scope) {
        "" => Err(OAuthError::invalid_scope(scope, redirect_uri)),
        scope => Ok(scope.to_owned()),
    });
    scopes.collect()
}

/// `trim($text)`.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\n', '\r', '\t', '\u{b}', '\0'])
}

/// `parseParam($parameter, $request, $default)`: an empty parameter does not
/// count.
fn parameter(
    request: &PhpArray,
    name: &str,
    default: Option<&str>,
) -> Result<Option<String>, OAuthError> {
    let value = match request.get(&Key::from(name)) {
        None | Some(Value::Null) => String::new(),
        Some(Value::Array(_) | Value::Object(_)) => {
            return Err(OAuthError::invalid_request(name, None));
        }
        Some(value) => {
            let value = value.to_php_string().unwrap_or_default();
            value.to_string_lossy().into_owned()
        }
    };
    let filled = |text: &str| Some(trim(text).to_owned()).filter(|text| !text.is_empty());
    Ok(filled(&value).or_else(|| filled(default?)))
}

/// `generateUniqueIdentifier()`. The original tries again after an identifier
/// that exists already, which does not occur with 320 random bits.
fn identifier() -> Result<String, Thrown> {
    let identifier = bin2hex(&random_bytes(RANDOM_LENGTH)?);
    Ok(String::from_utf8_lossy(&identifier).into_owned())
}

fn expiry(lifetime: &str) -> Result<DateTimeImmutable, Thrown> {
    modify(&utc_date("now")?, lifetime)
}

/// `$date->getTimestamp()` of the present time.
fn timestamp() -> Result<i64, Thrown> {
    Ok(utc_date("now")?.get_timestamp())
}

/// `decrypt($text)`, and the JSON object in it.
fn decrypted(server: &Server<'_>, text: &str) -> Result<Option<serde_json::Value>, Failure> {
    let text = crypt::decrypt(text, &server.password)?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// `setScope(implode(' ', $scopes))`.
fn stored(scopes: &[String]) -> Value {
    let scopes = scopes.join(" ");
    if scopes.is_empty() {
        Value::Null
    } else {
        scopes.into()
    }
}
