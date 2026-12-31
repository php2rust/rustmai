//! `Oidc/IdToken.php`: checks the token that says who the user is.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::hash::hash_equals;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier as _;
use rsa::{BoxedUint, PublicKey};
use sha2::{Digest as _, Sha256};

use crate::encoding::{decode, encode};
use crate::failure::Failure;
use crate::settings::{DEPTH, Settings, item, string};

const LONGEST_TOKEN: usize = 32_768;
/// The shortest and the longest modulus of a key, in bytes.
const MODULUS: std::ops::RangeInclusive<usize> = 256..=1_024;
const LONGEST_EXPONENT: usize = 8;
const MIN_KEY_BITS: usize = 2_048;
const MAX_KEY_BITS: usize = 8_192;
const LONGEST_SUBJECT: usize = 255;
/// The difference between two clocks that is permitted, in seconds.
const CLOCK_DRIFT: i64 = 60;
/// The highest age of a token, in seconds.
const MAX_AGE: i64 = 660;

/// A part of a token: an array in JSON.
fn part(text: &str) -> Result<PhpArray, Failure> {
    let json = decode(text)?;
    match decode_assoc(&json, DEPTH, false).map_err(|_| Failure::JSON)? {
        Value::Array(part) => Ok(part),
        _ => Ok(PhpArray::new()),
    }
}

/// The key of the provider with the id in the header of the token.
fn find_key(keys: &PhpArray, id: &str) -> Result<PublicKey, Failure> {
    const INVALID: Failure = Failure("Invalid OIDC signing key.");
    let has_id = |key: &&PhpArray| string(&item(key, "kid")).as_deref() == Some(id);
    let arrays = keys.values().filter_map(|key| match key {
        Value::Array(key) => Some(key),
        _ => None,
    });
    let found: Vec<_> = arrays.filter(has_id).collect();
    let [key] = found.as_slice() else {
        return Err(Failure("Unknown or ambiguous OIDC signing key."));
    };
    let is_or_missing = |name: &str, wanted: &str| {
        let value = item(key, name);
        value.is_null() || string(&value).as_deref() == Some(wanted)
    };
    let operations = item(key, "key_ops");
    let can_verify = match &operations {
        Value::Null => true,
        Value::Array(operations) => operations
            .values()
            .any(|operation| string(operation).as_deref() == Some("verify")),
        _ => false,
    };
    let numbers = (string(&item(key, "n")), string(&item(key, "e")));
    let (Some(modulus), Some(exponent)) = numbers else {
        return Err(INVALID);
    };
    if string(&item(key, "kty")).as_deref() != Some("RSA")
        || !is_or_missing("use", "sig")
        || !is_or_missing("alg", "RS256")
        || !can_verify
    {
        return Err(INVALID);
    }
    let (modulus, exponent) = (decode(&modulus)?, decode(&exponent)?);
    if !MODULUS.contains(&modulus.len()) || exponent.len() > LONGEST_EXPONENT {
        return Err(Failure("Unsupported OIDC signing key size."));
    }
    let number = BoxedUint::from_be_slice_vartime;
    let sizes = MIN_KEY_BITS..=MAX_KEY_BITS;
    PublicKey::new_with_size_limits(number(&modulus), number(&exponent), sizes)
        .map_err(|_| Failure("Invalid OIDC signature."))
}

/// `verify($token, $keys, $config, $nonce, $accessToken)`: what the token
/// says.
pub(crate) fn verify(
    token: &str,
    keys: &PhpArray,
    settings: &Settings,
    nonce: &str,
    access_token: Option<&str>,
) -> Result<PhpArray, Failure> {
    const INVALID: Failure = Failure("Invalid OIDC signature.");
    let parts: Vec<_> = token.split('.').collect();
    let &[header, payload, signature] = parts.as_slice() else {
        return Err(Failure("Invalid OIDC token."));
    };
    if token.len() > LONGEST_TOKEN {
        return Err(Failure("Invalid OIDC token."));
    }
    let metadata = part(header)?;
    let id = string(&item(&metadata, "kid")).filter(|id| !id.is_empty());
    let is_supported = string(&item(&metadata, "alg")).as_deref() == Some("RS256")
        && item(&metadata, "crit").is_null();
    let id = id.filter(|_| is_supported);
    let id = id.ok_or(Failure("Unsupported OIDC token header."))?;
    let key = VerifyingKey::<Sha256>::new(find_key(keys, &id)?);
    let signature = decode(signature)?;
    let signature = Signature::try_from(signature.as_slice()).map_err(|_| INVALID)?;
    let signed = format!("{header}.{payload}");
    key.verify(signed.as_bytes(), &signature)
        .map_err(|_| INVALID)?;

    let claims = part(payload)?;
    verify_claims(&claims, settings, nonce)?;
    if let Some(hash) = claims.get(&Key::from("at_hash")) {
        let expected = access_token.map(|token| {
            let digest = Sha256::digest(token.as_bytes());
            encode(&digest[..digest.len() / 2])
        });
        if expected.is_none() || string(hash) != expected {
            return Err(Failure("Invalid OIDC access token hash."));
        }
    }
    Ok(claims)
}

/// The audience of a token: this program, and others only if the settings
/// have them.
fn verify_audience(claims: &PhpArray, settings: &Settings) -> Result<(), Failure> {
    let client_id = settings.client_id.as_str();
    let audience = item(claims, "aud");
    let audience = match &audience {
        Value::String(_) => vec![audience],
        Value::Array(list) if list.is_list() => list.values().cloned().collect(),
        _ => Vec::new(),
    };
    let is_client = |entry: &Value| string(entry).as_deref() == Some(client_id);
    if !audience.iter().any(is_client) {
        return Err(Failure(
            "ID token audience does not include the configured client ID.",
        ));
    }
    let is_known = |entry: &Value| {
        is_client(entry) || string(entry).is_some_and(|entry| settings.audiences.contains(&entry))
    };
    if !audience.iter().all(is_known) {
        return Err(Failure(
            "ID token includes an unconfigured additional audience.",
        ));
    }
    let party = claims.get(&Key::from("azp"));
    let needs_party = audience.len() > 1 || party.is_some();
    if needs_party && !party.is_some_and(is_client) {
        return Err(Failure(
            "ID token authorized party does not match the configured client ID.",
        ));
    }
    Ok(())
}

/// `verifyClaims($claims, $config, $nonce)`.
fn verify_claims(claims: &PhpArray, settings: &Settings, nonce: &str) -> Result<(), Failure> {
    let number = |name: &str| match item(claims, name) {
        Value::Int(number) => Some(number),
        _ => None,
    };
    if string(&item(claims, "iss")).as_ref() != Some(&settings.issuer) {
        return Err(Failure(
            "ID token issuer does not match the configured issuer.",
        ));
    }
    verify_audience(claims, settings)?;
    let subject = string(&item(claims, "sub"));
    if !subject.is_some_and(|subject| (1..=LONGEST_SUBJECT).contains(&subject.len())) {
        return Err(Failure("ID token subject is invalid."));
    }
    let now = DateTimeImmutable::now().get_timestamp();
    if number("exp").is_none_or(|time| time <= now) {
        return Err(Failure(
            "ID token expiration is missing, invalid or expired.",
        ));
    }
    if number("iat").is_none_or(|time| time > now + CLOCK_DRIFT || time < now - MAX_AGE) {
        return Err(Failure(
            "ID token issue time is invalid or outside the accepted window.",
        ));
    }
    let has_start = claims.get(&Key::from("nbf")).is_some();
    if has_start && number("nbf").is_none_or(|time| time > now + CLOCK_DRIFT) {
        return Err(Failure(
            "ID token is not yet valid or its not-before time is invalid.",
        ));
    }
    let own = string(&item(claims, "nonce")).unwrap_or_default();
    if !hash_equals(nonce.as_bytes(), own.as_bytes()) {
        return Err(Failure(
            "ID token nonce does not match the browser session.",
        ));
    }
    Ok(())
}

/// The texts that a claim has: one text, or a list.
pub(crate) fn texts(claim: &Value) -> Vec<String> {
    match claim {
        Value::Array(list) if list.is_list() => list.values().filter_map(string).collect(),
        value => string(value).into_iter().collect(),
    }
}
