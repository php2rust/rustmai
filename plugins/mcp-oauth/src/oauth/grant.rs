//! `AuthCodeGrant.php`, `RefreshTokenGrant.php` and `BearerTokenResponse.php`:
//! a client gets an access token for a code or for a refresh token.

use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, PAD, URL_SAFE_NO_PAD};
use base64::{Engine as _, alphabet};
use kimai_rs::doctrine::entity::{read, text, write};
use php2rs_compatibility_tools::hash::hash_equals;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use symfony_password_hasher::php::password::password_verify;

use super::authorize::{CODE_TEXT, METHOD};
use super::error::{Failure, OAuthError};
use super::{
    ACCESS_LIFETIME, CODE_GRANT, Client, REFRESH_GRANT, REFRESH_LIFETIME, Server, decrypted,
    expiry, identifier, parameter, runtime_error, scopes, stored, timestamp,
};
use crate::crypt;
use crate::entity::{ACCESS_TOKEN, REFRESH_TOKEN, create, is_later};
use crate::store::{self, value_of};

/// What a code has in it.
#[derive(Serialize, Deserialize)]
pub(super) struct CodePayload {
    pub client_id: String,
    pub redirect_uri: Option<String>,
    pub auth_code_id: String,
    pub scopes: Vec<String>,
    pub user_id: String,
    pub expire_time: i64,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
}

/// What a refresh token has in it.
#[derive(Serialize, Deserialize)]
struct RefreshPayload {
    client_id: String,
    refresh_token_id: String,
    access_token_id: String,
    scopes: Vec<String>,
    user_id: String,
    expire_time: i64,
}

/// The data of a form, and the header of a request for a token.
pub(super) struct TokenRequest<'a> {
    pub body: &'a PhpArray,
    pub authorization: Option<&'a str>,
}

impl TokenRequest<'_> {
    /// `getBasicAuthCredentials($request)`.
    fn basic(&self) -> Option<(String, String)> {
        let credentials = basic(self.authorization?)?;
        let (user, password) = credentials.split_once(':')?;
        (!user.is_empty()).then(|| (user.to_owned(), password.to_owned()))
    }

    fn get(&self, name: &str) -> Result<Option<String>, OAuthError> {
        parameter(self.body, name, None)
    }

    fn required(&self, name: &str) -> Result<String, OAuthError> {
        let missing = || OAuthError::invalid_request(name, None);
        self.get(name)?.ok_or_else(missing)
    }

    /// `validateClient($request)`.
    fn client(&self, server: &Server<'_>) -> Result<Client, Failure> {
        let (user, password) = self.basic().unzip();
        let client_id = parameter(self.body, "client_id", user.as_deref())?;
        let client_id = client_id.ok_or_else(|| OAuthError::invalid_request("client_id", None))?;
        let secret = parameter(self.body, "client_secret", password.as_deref())?;
        let client = server.client(&client_id)?;
        let client = client.ok_or_else(OAuthError::invalid_client)?;
        if client.is_confidential {
            let secret =
                secret.ok_or_else(|| OAuthError::invalid_request("client_secret", None))?;
            let hash = text(&read(&client.entity, "secret")?);
            if !hash.is_some_and(|hash| password_verify(secret.as_bytes(), &hash)) {
                return Err(OAuthError::invalid_client().into());
            }
        }
        Ok(client)
    }
}

/// `base64_decode($text, true)`, which does not need the padding.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    PAD.with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// The credentials of a header with the method Basic.
pub(super) fn basic(authorization: &str) -> Option<String> {
    const METHOD: &str = "Basic ";
    let (method, credentials) = authorization.split_at_checked(METHOD.len())?;
    if !method.eq_ignore_ascii_case(METHOD) {
        return None;
    }
    let credentials = BASE64.decode(credentials).ok()?;
    Some(String::from_utf8_lossy(&credentials).into_owned())
}

/// `respondToAccessTokenRequest($request, $response)`: the data of the answer.
pub(super) fn respond(
    server: &Server<'_>,
    request: &TokenRequest<'_>,
) -> Result<PhpArray, Failure> {
    let grant = request.body.get(&Key::from("grant_type"));
    let grant = match grant {
        Some(Value::String(grant)) => grant.to_string_lossy(),
        _ => return Err(OAuthError::unsupported_grant_type().into()),
    };
    match &*grant {
        CODE_GRANT => use_code(server, request),
        REFRESH_GRANT => refresh(server, request),
        _ => Err(OAuthError::unsupported_grant_type().into()),
    }
}

fn use_code(server: &Server<'_>, request: &TokenRequest<'_>) -> Result<PhpArray, Failure> {
    let client = request.client(server)?;
    let code = request.required("code")?;
    let payload = decrypted(server, &code)?.ok_or_else(|| {
        OAuthError::invalid_grant("Cannot validate the provided authorization code")
    })?;
    if payload.get("auth_code_id").is_none() {
        let hint = "Authorization code malformed";
        return Err(OAuthError::invalid_request("code", Some(hint)).into());
    }
    let payload: CodePayload = from_json(payload)?;
    check_code(server, request, &client, &payload)?;
    let scopes = client.permitted(payload.scopes.clone());

    let verifier = request.get("code_verifier")?;
    match &payload.code_challenge {
        Some(challenge) => {
            let method = payload.code_challenge_method.as_deref();
            check_challenge(challenge, method, verifier.as_deref())?;
        }
        None if verifier.is_some() => {
            let hint = "code_verifier received when no code_challenge is present";
            return Err(OAuthError::invalid_request("code_challenge", Some(hint)).into());
        }
        None => {}
    }
    // As in the original, the tokens are stored before the code is used up. A
    // second request with the same code gets a refusal.
    let answer = issue(server, client, &payload.user_id, scopes)?;
    let code = store::code(server.database, &payload.auth_code_id)?;
    let code =
        code.ok_or_else(|| OAuthError::invalid_grant("Authorization code is no longer valid."))?;
    if !store::mark_used(server.database, &code)? {
        let hint = "Authorization code has already been used.";
        return Err(OAuthError::invalid_grant(hint).into());
    }
    Ok(answer)
}

fn from_json<T: for<'a> Deserialize<'a>>(payload: serde_json::Value) -> Result<T, Thrown> {
    serde_json::from_value(payload).map_err(|error| runtime_error(error.to_string()))
}

/// `validateAuthorizationCode($authCodePayload, $client, $request)`.
fn check_code(
    server: &Server<'_>,
    request: &TokenRequest<'_>,
    client: &Client,
    payload: &CodePayload,
) -> Result<(), Failure> {
    if timestamp()? > payload.expire_time {
        return Err(OAuthError::invalid_grant("Authorization code has expired").into());
    }
    let code = store::code(server.database, &payload.auth_code_id)?;
    let is_active = match &code {
        Some(code) => read(code, "usedAt")?.is_null() && is_later(code, "expiresAt")?,
        None => false,
    };
    if !is_active {
        return Err(OAuthError::invalid_grant("Authorization code has been revoked").into());
    }
    if payload.client_id != client.id {
        let hint = "Authorization code was not issued to this client";
        return Err(OAuthError::invalid_request("code", Some(hint)).into());
    }
    let redirect_uri = request.get("redirect_uri")?;
    if payload.redirect_uri.is_some() && redirect_uri.is_none() {
        return Err(OAuthError::invalid_request("redirect_uri", None).into());
    }
    if redirect_uri.is_some() && payload.redirect_uri != redirect_uri {
        let hint = "Invalid redirect URI";
        return Err(OAuthError::invalid_request("redirect_uri", Some(hint)).into());
    }
    Ok(())
}

/// `validateCodeChallenge($authCodePayload, $codeVerifier)`.
fn check_challenge(
    challenge: &str,
    method: Option<&str>,
    verifier: Option<&str>,
) -> Result<(), OAuthError> {
    let name = "code_verifier";
    let verifier = verifier.ok_or_else(|| OAuthError::invalid_request(name, None))?;
    let pattern = CODE_TEXT.as_ref();
    if !pattern.is_some_and(|pattern| pattern.is_match(verifier)) {
        let hint = "Code Verifier must follow the specifications of RFC-7636.";
        return Err(OAuthError::invalid_request(name, Some(hint)));
    }
    let method = method.unwrap_or_default();
    if method != METHOD {
        // No code has the other method, because the first part refuses it.
        let hint = format!("Unsupported code challenge method `{method}`");
        return Err(OAuthError::server_error(&hint));
    }
    let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    if hash_equals(expected.as_bytes(), challenge.as_bytes()) {
        Ok(())
    } else {
        Err(OAuthError::invalid_grant(
            "Failed to verify `code_verifier`.",
        ))
    }
}

/// `RefreshTokenGrant::respondToAccessTokenRequest(…)`.
fn refresh(server: &Server<'_>, request: &TokenRequest<'_>) -> Result<PhpArray, Failure> {
    let client = request.client(server)?;
    let token = request.required("refresh_token")?;
    let refusal = OAuthError::invalid_refresh_token;
    let old = decrypted(server, &token)?;
    let old = old.ok_or_else(|| refusal("Cannot decrypt the refresh token"))?;
    if old.get("client_id").and_then(|id| id.as_str()) != Some(&client.id) {
        return Err(refusal("Token is not linked to client").into());
    }
    let old: RefreshPayload = from_json(old)?;
    if old.expire_time < timestamp()? {
        return Err(refusal("Token has expired").into());
    }
    let stored = store::refresh_token(server.database, &old.refresh_token_id)?;
    let stored = stored.ok_or_else(|| refusal("Token has been revoked"))?;
    if !read(&stored, "revokedAt")?.is_null() || !is_later(&stored, "expiresAt")? {
        return Err(refusal("Token has been revoked").into());
    }

    let scope = parameter(request.body, "scope", Some(&old.scopes.join(" ")))?;
    let scopes = scopes(scope.as_deref(), None)?;
    if let Some(scope) = scopes.iter().find(|scope| !old.scopes.contains(scope)) {
        return Err(OAuthError::invalid_scope(scope, None).into());
    }
    let scopes = client.permitted(scopes);

    if let Some(access) = store::access_token(server.database, &old.access_token_id)?
        && is_later(&access, "expiresAt")?
    {
        store::set_now(&access, "expiresAt")?;
        server.database.store(&access)?;
    }
    if !store::mark_revoked(server.database, &stored)? {
        return Err(refusal("Refresh token has already been used.").into());
    }
    issue(server, client, &old.user_id, scopes)
}

/// `issueAccessToken(…)`, `issueRefreshToken(…)` and the answer with them.
fn issue(
    server: &Server<'_>,
    client: Client,
    user_id: &str,
    scopes: Vec<String>,
) -> Result<PhpArray, Failure> {
    use kimai_rs::doctrine::mapping::USER;
    let user = store::find(server.database, USER, to_int(&user_id.into()))?;
    let user =
        user.ok_or_else(|| OAuthError::server_error("Access token references unknown user."))?;
    let token = |class: &str, lifetime: &str| -> Result<(Object, String, i64), Thrown> {
        let (entity, token, expires_at) = (create(class)?, identifier()?, expiry(lifetime)?);
        let end = expires_at.get_timestamp();
        for (property, value) in [
            ("client", Value::Object(client.entity.clone())),
            ("user", Value::Object(user.clone())),
            ("token", token.as_str().into()),
            ("scope", stored(&scopes)),
            ("expiresAt", value_of(expires_at)),
        ] {
            write(&entity, property, value)?;
        }
        Ok((entity, token, end))
    };
    let (access, access_id, access_end) = token(ACCESS_TOKEN, ACCESS_LIFETIME)?;
    server.database.store(&access)?;
    let (refresh, refresh_id, refresh_end) = token(REFRESH_TOKEN, REFRESH_LIFETIME)?;
    write(&refresh, "accessToken", Value::Object(access))?;
    server.database.store(&refresh)?;

    let payload = RefreshPayload {
        client_id: client.id,
        refresh_token_id: refresh_id,
        access_token_id: access_id.clone(),
        scopes,
        user_id: user_id.to_owned(),
        expire_time: refresh_end,
    };
    let payload = serde_json::to_string(&payload);
    let payload = payload.map_err(|error| runtime_error(error.to_string()))?;
    Ok(php_array![
        "token_type" => "Bearer",
        "expires_in" => access_end - timestamp()?,
        "access_token" => access_id,
        "refresh_token" => crypt::encrypt(&payload, &server.password)?,
    ])
}
