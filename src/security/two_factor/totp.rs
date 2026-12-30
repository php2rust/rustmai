//! The codes of an authenticator app: `TotpAuthenticator.php` and
//! `TotpAuthenticatorTwoFactorProvider.php` of scheb/2fa-totp, the parts of
//! spomky-labs/otphp that they use, and `src/Security/TotpReplayProtection.php`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use php2rs_compatibility_tools::hash::{Output, hash, hash_equals};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::rawurlencode;
use php2rs_compatibility_tools::value::{PhpString, Thrown};
use symfony_security_core::Error;
use symfony_security_core::user::UserRef;
use totp_rs::{Builder, Secret, Totp};

use super::{Provider, now};
use crate::constants::SOFTWARE;
use crate::user::User;

/// The seconds for which a code is valid.
const PERIOD: i64 = 30;
/// `scheb_two_factor.totp.leeway`: the difference in seconds that a clock can
/// have.
const LEEWAY: i64 = 29;
/// `TotpReplayProtection::CLOCK_DRIFT`.
const CLOCK_DRIFT: i64 = 30;
/// The bytes of a new secret.
const SECRET_LENGTH: i64 = 32;

/// The codes that a user sent, with the time when they are not valid any
/// more. The original has them in its cache.
static USED_CODES: LazyLock<Mutex<HashMap<PhpString, i64>>> = LazyLock::new(Mutex::default);

/// `generateSecret()`.
///
/// # Errors
///
/// The system gives no random bytes.
pub fn generate_secret() -> Result<String, Thrown> {
    let bytes = random_bytes(SECRET_LENGTH)?;
    Ok(Secret::from(bytes).to_base32())
}

/// `getQRContent($user)`: the address that an authenticator app reads.
///
/// The original has an error page for a user whose name has a colon.
pub fn provisioning_uri(username: &str, secret: &str) -> String {
    let encode = |text: &str| String::from_utf8_lossy(&rawurlencode(text.as_bytes())).into_owned();
    let label = encode(&format!("{SOFTWARE}:{username}"));
    let (issuer, secret) = (encode(SOFTWARE), encode(secret));
    format!("otpauth://totp/{label}?issuer={issuer}&secret={secret}")
}

/// The code without spaces: "123 456" and "123456" are the same.
fn without_spaces(code: &str) -> String {
    let is_space = |character: char| character.is_ascii_whitespace() || character == '\u{b}';
    code.chars().filter(|&c| !is_space(c)).collect()
}

fn generator(secret: &str) -> Result<Totp, Thrown> {
    let secret = secret.trim_matches('=').to_ascii_uppercase();
    let secret = Secret::try_from_base32(secret).map_err(|_| {
        let message = "Unable to decode the secret. Is it correctly base32 encoded?";
        Thrown::new("RuntimeException", message, 0)
    })?;
    Ok(Builder::new().with_secret(secret).build_noncompliant())
}

/// `checkCode($user, $code)` at a time, without the check for a second use.
///
/// # Errors
///
/// The secret is not a Base32 text.
pub fn is_valid_at(secret: &str, code: &str, timestamp: i64) -> Result<bool, Thrown> {
    let code = without_spaces(code);
    if code.is_empty() {
        return Ok(false);
    }
    let totp = generator(secret)?;
    let is_code_of = |time: i64| {
        let expected = totp.generate(time.max(0).cast_unsigned()).to_string();
        hash_equals(expected.as_bytes(), code.as_bytes())
    };
    let times = [timestamp - LEEWAY, timestamp, timestamp + LEEWAY];
    Ok(times.into_iter().any(is_code_of))
}

/// `isReplayedCode($user, $code)`: remembers the code, and tells if the user
/// sent it before.
fn is_used(username: &str, code: &str, timestamp: i64) -> Result<bool, Thrown> {
    let text = format!("{username}\0{}", without_spaces(code));
    let key = hash(b"sha256", text.as_bytes(), Output::Hex)?;
    let mut codes = USED_CODES.lock().unwrap_or_else(PoisonError::into_inner);
    codes.retain(|_, expires| *expires > timestamp);
    let expires = timestamp + PERIOD + 2 * LEEWAY + CLOCK_DRIFT;
    let is_used = codes.contains_key(&key);
    codes.entry(key).or_insert(expires);
    drop(codes);
    Ok(is_used)
}

/// `checkCode($user, $code)`: a code is valid only one time.
///
/// # Errors
///
/// The secret is not a Base32 text.
pub fn check_code(username: &str, secret: &str, code: &str) -> Result<bool, Thrown> {
    let now = now();
    let is_correct = is_valid_at(secret, code, now)?;
    if is_correct && is_used(username, code, now)? {
        tracing::warn!("TOTP login failed: code was already used");
        return Ok(false);
    }
    Ok(is_correct)
}

/// The provider `totp`.
pub struct TotpProvider;

impl TotpProvider {
    /// The secret of a user who uses an authenticator app.
    fn secret(user: &UserRef) -> Result<Option<&str>, Error> {
        match User::of(user).and_then(User::totp_secret) {
            Some("") => Err(Error::php(
                "LogicException",
                "Cannot create TOTP configuration, user has no TOTP secret",
            )),
            secret => Ok(secret),
        }
    }
}

impl Provider for TotpProvider {
    fn name(&self) -> &'static str {
        "totp"
    }

    fn is_active(&self, user: &UserRef) -> Result<bool, Error> {
        Ok(Self::secret(user)?.is_some())
    }

    fn is_valid_code(&self, user: &UserRef, code: &str) -> Result<bool, Error> {
        let Some(secret) = Self::secret(user)? else {
            return Ok(false);
        };
        let name = user.get_user_identifier();
        check_code(&name, secret, code).map_err(Error::thrown)
    }
}
