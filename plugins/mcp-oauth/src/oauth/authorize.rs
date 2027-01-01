//! `Grant/AuthCodeGrant.php`: the first part, in which a user lets a client
//! work in their name.

use std::sync::LazyLock;

use kimai_rs::doctrine::entity::{id, write};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use regex::Regex;

use super::error::{Failure, OAuthError, with_query};
use super::grant::CodePayload;
use super::redirect_uri::is_allowed;
use super::{CODE_LIFETIME, Client, Server, expiry, identifier, parameter, scopes};
use crate::crypt;
use crate::entity::{CODE, create};
use crate::store::value_of;

/// The only method for a code challenge that the plugin accepts.
pub(super) const METHOD: &str = "S256";
/// The other method that the library knows.
const PLAIN: &str = "plain";

/// What a code challenge and a code verifier look like.
pub(super) static CODE_TEXT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^[A-Za-z0-9\\-._~]{43,128}$").ok());

/// `AuthorizationRequest`.
pub(super) struct AuthorizationRequest {
    pub client: Client,
    pub redirect_uri: Option<String>,
    pub state: Option<String>,
    pub scopes: Vec<String>,
    /// The code challenge with its method.
    pub challenge: Option<(String, String)>,
}

/// `canRespondToAuthorizationRequest($request)`.
fn asks_for_code(query: &PhpArray) -> bool {
    let get = |name: &str| query.get(&Key::from(name));
    let is_code = matches!(get("response_type"), Some(Value::String(kind)) if kind == "code");
    is_code && get("client_id").is_some_and(|client| !client.is_null())
}

/// `validateAuthorizationRequest($request)`. `basic_user` is the name that a
/// client sends with the method Basic.
pub(super) fn validate(
    server: &Server<'_>,
    query: &PhpArray,
    basic_user: Option<&str>,
) -> Result<AuthorizationRequest, Failure> {
    if !asks_for_code(query) {
        return Err(OAuthError::unsupported_grant_type().into());
    }
    let client = parameter(query, "client_id", basic_user)?;
    let client = client.ok_or_else(|| OAuthError::invalid_request("client_id", None))?;
    let client = server.client(&client)?;
    let client = client.ok_or_else(OAuthError::invalid_client)?;

    let redirect_uri = parameter(query, "redirect_uri", None)?;
    let first = match (&redirect_uri, client.redirect_uris.as_slice()) {
        (Some(uri), allowed) if is_allowed(uri, allowed) => uri,
        (None, [only]) => only,
        _ => return Err(OAuthError::invalid_client().into()),
    };
    let state = parameter(query, "state", None)?;
    let scope = parameter(query, "scope", None)?;
    let back = with_query(first, &state_query(state.as_deref()));
    let scopes = scopes(scope.as_deref(), Some(&back))?;

    let challenge = challenge(query)?;
    if challenge.is_none() && !client.is_confidential {
        let hint = "Code challenge must be provided for public clients";
        return Err(OAuthError::invalid_request("code_challenge", Some(hint)).into());
    }
    Ok(AuthorizationRequest {
        client,
        redirect_uri,
        state,
        scopes,
        challenge,
    })
}

fn state_query(state: Option<&str>) -> PhpArray {
    state.map_or_else(PhpArray::new, |state| php_array!["state" => state])
}

fn challenge(query: &PhpArray) -> Result<Option<(String, String)>, OAuthError> {
    let Some(challenge) = parameter(query, "code_challenge", None)? else {
        return Ok(None);
    };
    let method = parameter(query, "code_challenge_method", Some(PLAIN))?;
    let method = method.unwrap_or_default();
    if method != METHOD && method != PLAIN {
        let hint = "Code challenge method must be one of `S256`, `plain`";
        return Err(OAuthError::invalid_request(
            "code_challenge_method",
            Some(hint),
        ));
    }
    let pattern = CODE_TEXT.as_ref();
    if !pattern.is_some_and(|pattern| pattern.is_match(&challenge)) {
        let hint = "Code challenge must follow the specifications of RFC-7636.";
        return Err(OAuthError::invalid_request("code_challenge", Some(hint)));
    }
    Ok(Some((challenge, method)))
}

/// The address to go to, and the parameters that it gets.
pub(super) struct Redirect {
    pub uri: String,
    pub query: PhpArray,
}

/// `completeAuthorizationRequest($authorizationRequest)`.
pub(super) fn complete(
    server: &Server<'_>,
    request: AuthorizationRequest,
    user: &Object,
    is_approved: bool,
) -> Result<Redirect, Failure> {
    let state = state_query(request.state.as_deref());
    let first = || request.client.redirect_uris.first().cloned();
    let uri = request.redirect_uri.clone().or_else(first);
    let uri = uri.unwrap_or_default();
    if !is_approved {
        let uri = with_query(&uri, &state);
        return Err(OAuthError::access_denied("The user denied the request", uri).into());
    }

    let code = identifier()?;
    let expires_at = expiry(CODE_LIFETIME)?;
    let (challenge, method) = request.challenge.unzip();
    let payload = CodePayload {
        client_id: request.client.id.clone(),
        redirect_uri: request.redirect_uri.clone(),
        auth_code_id: code.clone(),
        user_id: id(user)?.to_string(),
        expire_time: expires_at.get_timestamp(),
        code_challenge: challenge,
        code_challenge_method: method,
        scopes: request.scopes,
    };
    let entity = create(CODE)?;
    let redirect_uri = request.redirect_uri.unwrap_or_default();
    for (property, value) in [
        ("client", Value::Object(request.client.entity)),
        ("user", Value::Object(user.clone())),
        ("code", code.into()),
        ("redirectUri", redirect_uri.into()),
        ("scope", super::stored(&payload.scopes)),
        ("expiresAt", value_of(expires_at)),
    ] {
        write(&entity, property, value)?;
    }
    server.database.store(&entity)?;

    let payload = serde_json::to_string(&payload);
    let payload = payload.map_err(|error| super::runtime_error(error.to_string()))?;
    let mut query = php_array!["code" => crypt::encrypt(&payload, &server.password)?];
    for (name, value) in state.iter() {
        query.insert(name.clone(), value.clone());
    }
    Ok(Redirect { uri, query })
}
