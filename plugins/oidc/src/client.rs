//! `Oidc/Client.php`: the requests to the provider.

use kimai_rs::error::throwable;
use kimai_rs::http_client;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::hash::hash_equals;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::rawurlencode;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use sha2::{Digest as _, Sha256};
use symfony_http_client::callback::Callback;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::{Exception, Kind};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::encoding::encode;
use crate::failure::Failure;
use crate::id_token::verify;
use crate::settings::{Settings, item, origin, string};

/// The place in the session for the sign-in that goes on.
const SESSION_KEY: &str = "kimai_oidc.transaction";
/// The time for a sign-in, in seconds.
const MAX_AGE: i64 = 600;
/// The bytes of a random value.
const RANDOM_LENGTH: i64 = 32;
const LONGEST_CODE: usize = 8_192;
/// The bytes of an answer of the provider.
const LARGEST_ANSWER: i64 = 262_144;
/// Times in seconds.
const TIMEOUT: i64 = 5;
const LONGEST_REQUEST: i64 = 10;
const OK: i64 = 200;

/// Why a step does not go on: a reason for the log, or an error of this
/// program.
pub(crate) enum Stop {
    Failure(Failure),
    Error(Throwable),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Failure(failure)
    }
}

impl From<Throwable> for Stop {
    fn from(error: Throwable) -> Self {
        Self::Error(error)
    }
}

fn random() -> Result<String, Throwable> {
    let bytes = random_bytes(RANDOM_LENGTH).map_err(throwable)?;
    Ok(encode(&bytes))
}

fn now() -> i64 {
    DateTimeImmutable::now().get_timestamp()
}

/// Stops an answer that is too large.
fn check_size(sizes: &[Value]) -> Result<Value, Exception> {
    let is_large = |size: &Value| matches!(size, Value::Int(size) if *size > LARGEST_ANSWER);
    if sizes.iter().take(2).any(is_large) {
        return Err(Exception::transport("OIDC response is too large."));
    }
    Ok(Value::Null)
}

/// `json($method, $url, $options)`.
fn json(method: &str, url: &str, own: PhpArray) -> Result<PhpArray, Failure> {
    let mut options = own;
    let general = php_array![
        "headers" => php_array!["Accept" => "application/json"],
        "max_redirects" => 0,
        "timeout" => TIMEOUT,
        "max_duration" => LONGEST_REQUEST,
        "on_progress" => Callback::object(check_size),
    ];
    for (name, value) in general.iter() {
        options.insert(name.clone(), value.clone());
    }
    let failed = |error: Exception| {
        tracing::debug!("the request to the provider failed: {error}");
        match error.kind() {
            Kind::Json => Failure::JSON,
            _ => Failure::PROVIDER,
        }
    };
    let client = http_client::create().map_err(failed)?;
    let response = client.request(method, url.as_bytes(), options);
    let response = response.map_err(failed)?;
    if response.get_status_code().map_err(failed)? != OK {
        return Err(Failure(if method == "POST" {
            "OIDC token endpoint rejected the code exchange."
        } else {
            "OIDC discovery or signing-key endpoint rejected the request."
        }));
    }
    response.to_array(true).map_err(failed)
}

/// What the provider says about itself.
struct Provider {
    authorization: String,
    token: String,
    keys: String,
    /// Each answer has the name of the provider.
    names_itself: bool,
}

/// `discover($config)`.
fn discover(settings: &Settings) -> Result<Provider, Failure> {
    let issuer = settings.issuer.as_str();
    let own = origin(issuer)?;
    let address = issuer.trim_end_matches('/');
    let address = format!("{address}/.well-known/openid-configuration");
    let provider = json("GET", &address, PhpArray::new())?;
    if string(&item(&provider, "issuer")).as_deref() != Some(issuer) {
        return Err(Failure("OIDC discovery issuer mismatch."));
    }
    let endpoint = |name| {
        const UNEXPECTED: Failure = Failure("Unexpected OIDC endpoint origin.");
        let address = string(&item(&provider, name)).ok_or(UNEXPECTED)?;
        let is_own = origin(&address)? == own;
        is_own.then_some(address).ok_or(UNEXPECTED)
    };
    let names_itself = item(&provider, "authorization_response_iss_parameter_supported");
    Ok(Provider {
        authorization: endpoint("authorization_endpoint")?,
        token: endpoint("token_endpoint")?,
        keys: endpoint("jwks_uri")?,
        names_itself: names_itself == Value::Bool(true),
    })
}

/// `begin($request)`: the address of the provider for a new sign-in.
pub(crate) fn begin(request: &RequestHandle) -> Result<String, Stop> {
    let settings = Settings::read()?;
    let provider = discover(&settings)?;
    let (state, nonce, verifier) = (random()?, random()?, random()?);
    let challenge = encode(&Sha256::digest(verifier.as_bytes()));
    let transaction = php_array![
        "state" => state.as_str(),
        "nonce" => nonce.as_str(),
        "verifier" => verifier,
        "created" => now(),
        "issuer" => settings.issuer.as_str(),
        "client_id" => settings.client_id.as_str(),
        "redirect_uri" => settings.redirect_uri.as_str(),
    ];
    let session = request.with_mut(Request::get_session);
    let session = session.map_err(throwable)?;
    session
        .set(SESSION_KEY, Value::Array(transaction))
        .map_err(throwable)?;

    let mut scopes = vec!["openid"];
    for scope in &settings.scopes {
        if !scopes.contains(&scope.as_str()) {
            scopes.push(scope);
        }
    }
    let scopes = scopes.join(" ");
    let query = [
        ("response_type", "code"),
        ("client_id", &settings.client_id),
        ("redirect_uri", &settings.redirect_uri),
        ("scope", &scopes),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ];
    let query = query.map(|(name, value)| {
        let value = rawurlencode(value.as_bytes());
        format!("{name}={}", String::from_utf8_lossy(&value))
    });
    Ok(format!("{}?{}", provider.authorization, query.join("&")))
}

/// `complete($request)`: what the provider says about the user who comes
/// back.
pub(crate) fn complete(settings: &Settings, request: &RequestHandle) -> Result<PhpArray, Stop> {
    const INVALID: Failure = Failure("Invalid OIDC authorization response.");
    let session = request.with_mut(Request::get_session);
    let session = session.map_err(throwable)?;
    let Value::Array(transaction) = session.get(SESSION_KEY, Value::Null).map_err(throwable)?
    else {
        return Err(Failure("OIDC transaction missing from the browser session.").into());
    };
    let query = request.with(|request| request.query().all().clone());
    let stored = |name| string(&item(&transaction, name)).unwrap_or_default();
    let state = string(&item(&query, "state"));
    if !state.is_some_and(|state| hash_equals(stored("state").as_bytes(), state.as_bytes())) {
        return Err(Failure("OIDC callback state does not match the browser session.").into());
    }
    session.remove(SESSION_KEY).map_err(throwable)?;

    let created = match item(&transaction, "created") {
        Value::Int(created) => created,
        _ => 0,
    };
    let issuer = query.get(&Key::from("iss"));
    let is_issuer = |value: &Value| string(value).as_ref() == Some(&settings.issuer);
    let code = string(&item(&query, "code"));
    let code = code.filter(|code| (1..=LONGEST_CODE).contains(&code.len()));
    let code = code.ok_or(INVALID)?;
    if created < now() - MAX_AGE
        || stored("issuer") != settings.issuer
        || stored("client_id") != settings.client_id
        || stored("redirect_uri") != settings.redirect_uri
        || query.get(&Key::from("error")).is_some()
        || issuer.is_some_and(|issuer| !is_issuer(issuer))
    {
        return Err(INVALID.into());
    }
    let provider = discover(settings)?;
    if provider.names_itself && issuer.is_none() {
        return Err(Failure("Missing OIDC response issuer.").into());
    }

    let body = php_array![
        "grant_type" => "authorization_code",
        "code" => code,
        "redirect_uri" => settings.redirect_uri.as_str(),
        "code_verifier" => stored("verifier"),
    ];
    let answer = json("POST", &provider.token, settings.token_options(body))?;
    let token = string(&item(&answer, "id_token"));
    let token = token.filter(|_| item(&answer, "error").is_null());
    let token = token.ok_or(Failure("Invalid OIDC token endpoint response."))?;
    let keys = json("GET", &provider.keys, PhpArray::new())?;
    let keys = match item(&keys, "keys") {
        Value::Array(keys) if keys.is_list() => keys,
        _ => return Err(Failure("Invalid OIDC key set.").into()),
    };
    let access_token = string(&item(&answer, "access_token"));
    let nonce = stored("nonce");
    let claims = verify(&token, &keys, settings, &nonce, access_token.as_deref())?;
    Ok(claims)
}
