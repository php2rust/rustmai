//! `Controller/OAuthController.php`: the addresses for a client and the page
//! on which a user lets it in.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, has_token, redirect_to, render, signed_in, url};
use kimai_rs::error::throwable;
use kimai_rs::security::FIREWALL;
use kimai_rs::services::Services;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::url::{http_build_query, parse_url, urldecode};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::{ContentValue, Request};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::util::target_path_trait::save_target_path;

use super::authorize::{METHOD, complete, validate};
use super::error::{Failure, OAuthError, authorization, json, redirect};
use super::grant::{TokenRequest, basic, respond};
use super::{CODE_GRANT, Client, REFRESH_GRANT, Server, trim};
use crate::store;

const CLASS: &str = "KimaiPlugin\\McpBundle\\Controller\\OAuthController";
/// The name of the token against forged requests.
const TOKEN: &str = "mcp_oauth_authorize";

/// The parameters that the page sends back.
const PARAMETERS: [&str; 7] = [
    "client_id",
    "response_type",
    "redirect_uri",
    "state",
    "scope",
    "code_challenge",
    "code_challenge_method",
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| action(services, CLASS, name, vec![], body);
    Class::new(CLASS)
        .with_method(method("discoveryAction", discovery))
        .with_method(method("resourceDiscoveryAction", resource_discovery))
        .with_method(method("authorizeAction", authorize))
        .with_method(method("tokenAction", token))
}

fn text(value: &PhpString) -> String {
    value.to_string_lossy().into_owned()
}

fn base_url(request: &RequestHandle) -> Result<String, Throwable> {
    let url = request.with_mut(Request::get_scheme_and_http_host);
    Ok(text(&url.map_err(throwable)?))
}

/// An answer that each client can keep for some minutes.
fn public(data: PhpArray) -> Result<Response, Throwable> {
    let headers = [("Cache-Control", "public, max-age=300")];
    let answer = JsonResponse::new(data.into(), 200, headers, false);
    Ok(answer.map_err(throwable)?.into())
}

fn list<const N: usize>(texts: [&str; N]) -> Value {
    PhpArray::list(texts.map(Value::from)).into()
}

/// `discoveryAction($request)`.
fn discovery(
    _: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let base = base_url(request)?;
    public(php_array![
        "issuer" => base.as_str(),
        "authorization_endpoint" => format!("{base}/oauth/authorize"),
        "token_endpoint" => format!("{base}/oauth/token"),
        "response_types_supported" => list(["code"]),
        "grant_types_supported" => list([CODE_GRANT, REFRESH_GRANT]),
        "token_endpoint_auth_methods_supported"
            => list(["none", "client_secret_basic", "client_secret_post"]),
        "code_challenge_methods_supported" => list([METHOD]),
        "scopes_supported" => list([]),
    ])
}

/// `resourceDiscoveryAction($request)`.
fn resource_discovery(
    _: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let base = base_url(request)?;
    public(php_array![
        "resource" => format!("{base}/mcp"),
        "authorization_servers" => list([&base]),
        "scopes_supported" => list([]),
        "bearer_methods_supported" => list(["header"]),
    ])
}

/// The answer to a request, also if the protocol refuses it.
fn answer(
    result: Result<Response, Failure>,
    request: &RequestHandle,
) -> Result<Response, Throwable> {
    match result {
        Ok(response) => Ok(response),
        Err(Failure::OAuth(error)) => error.answer(request),
        Err(Failure::Other(error)) => Err(error),
    }
}

/// `authorizeAction($request)`.
fn authorize(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    if services.current_user()?.is_none() {
        return ask_to_sign_in(services, request);
    }
    answer(show_or_complete(services, request), request)
}

fn is_post(request: &RequestHandle) -> Result<bool, Throwable> {
    let is_post = request.with_mut(|request| request.is_method("POST"));
    is_post.map_err(throwable)
}

/// The user comes back to this page after the sign-in.
fn ask_to_sign_in(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let target = request.with_mut(Request::get_request_uri);
    let mut target = text(&target.map_err(throwable)?);
    if is_post(request)? || !target.starts_with('/') {
        let query = request.with(|request| request.query().all().clone());
        let query = http_build_query(&query, b"&").unwrap_or_default();
        target = format!("/oauth/authorize?{}", String::from_utf8_lossy(&query));
    }
    if request.with(|request| request.has_session(false)) {
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        save_target_path(&*session, FIREWALL, target.as_str()).map_err(throwable)?;
    }
    let page = url(services, "login", php_array!["_target_path" => target])?;
    redirect_to(page.to_php_string().unwrap_or_default(), 302)
}

/// The body of a request as the library reads it: a form or JSON.
fn parsed_body(request: &RequestHandle) -> Result<PhpArray, Throwable> {
    const DEPTH: usize = 512;
    let is_json = request.with(|request| {
        let format = request.get_content_type_format();
        format.is_some_and(|format| format.as_bytes() == b"json")
    });
    if !is_json {
        return Ok(request.with(|request| request.request().all().clone()));
    }
    let content = request.with_mut(|request| request.get_content(false));
    let ContentValue::String(content) = content.map_err(throwable)? else {
        return Ok(PhpArray::new());
    };
    let data = decode_assoc(content.as_bytes(), DEPTH, true);
    Ok(match data {
        Ok(Value::Array(data)) => data,
        _ => PhpArray::new(),
    })
}

/// `mergeAuthorizeBodyIntoQuery($psrRequest)`: the two places of a parameter
/// must agree.
fn merged(mut query: PhpArray, body: &PhpArray) -> Result<PhpArray, OAuthError> {
    for name in PARAMETERS {
        let key = Key::from(name);
        let Some(value) = body.get(&key) else {
            continue;
        };
        if query.get(&key).is_some_and(|other| other != value) {
            let hint = format!("Conflicting {name} in query and body.");
            return Err(OAuthError::invalid_request(name, Some(&hint)));
        }
        query.insert(name, value.clone());
    }
    Ok(query)
}

/// `(string) $bag->get($name, '')`.
fn read(bag: &InputBag, name: &str) -> Result<String, Throwable> {
    let value = bag.get(name, Value::from("")).map_err(throwable)?;
    Ok(text(&value.to_php_string().unwrap_or_default()))
}

/// The page with the question, or the answer of the user to it.
fn show_or_complete(
    services: &Arc<Services>,
    request: &RequestHandle,
) -> Result<Response, Failure> {
    let mut query = request.with(|request| request.query().all().clone());
    if is_post(request)? {
        query = merged(query, &parsed_body(request)?)?;
    }
    let server = Server::create(services)?;
    let basic_user = request.with(|request| {
        let user = request.server().get("PHP_AUTH_USER", Value::Null);
        user.to_php_string().map(|user| text(&user))
    });
    let asked = validate(&server, &query, basic_user.as_deref())?;
    if let Some((_, method)) = &asked.challenge
        && method != METHOD
    {
        let hint = "Only S256 is supported.";
        return Err(OAuthError::invalid_request("code_challenge_method", Some(hint)).into());
    }
    let allowed = &asked.client.allowed_scopes;
    let mut scopes = asked.scopes.iter();
    let refused = scopes.find(|scope| !allowed.is_empty() && !allowed.contains(scope));
    if let Some(scope) = refused {
        return Err(OAuthError::invalid_scope(scope, None).into());
    }

    let is_get = request.with_mut(|request| request.is_method("GET"));
    if is_get.map_err(throwable)? {
        let page = question(
            services,
            request,
            &asked.client,
            asked.redirect_uri.as_deref(),
            &asked.scopes,
        );
        return Ok(page?);
    }
    if !has_token(services, request, TOKEN)? {
        let hint = "Invalid authorization request token.";
        return Err(OAuthError::invalid_request("_token", Some(hint)).into());
    }
    let decision = request.with(|request| {
        let bag = request.request();
        if bag.has("decision") {
            read(bag, "decision")
        } else {
            Ok("approve".to_owned())
        }
    })?;
    let is_approved = trim(&decision).eq_ignore_ascii_case("approve");
    let user = load(&services.database, &signed_in(services)?)?;
    let user = user
        .ok_or_else(|| OAuthError::server_error("Authorization code references unknown user."))?;
    let target = complete(&server, asked, &user, is_approved)?;
    Ok(redirect(&target.uri, &target.query)?)
}

/// The page on which a user lets a client in.
fn question(
    services: &Arc<Services>,
    request: &RequestHandle,
    client: &Client,
    redirect_uri: Option<&str>,
    scopes: &[String],
) -> Result<Response, Throwable> {
    let given = request.with(|request| {
        let query = request.query();
        let mut given = PhpArray::new();
        for name in PARAMETERS {
            let value = read(query, name)?;
            let value = match name {
                "state" if !query.has(name) => Value::Null,
                "code_challenge_method" => value.to_ascii_uppercase().into(),
                _ => value.into(),
            };
            given.insert(name, value);
        }
        Ok::<_, Throwable>(given)
    })?;
    let host = redirect_uri.and_then(|uri| parse_url(uri.as_bytes())?.host);
    let host = host.filter(|host| !host.is_empty());
    let user = load(&services.database, &signed_in(services)?).map_err(throwable)?;
    let first = client.redirect_uris.first().map(String::as_str);
    let tokens = scopes.iter().map(|scope| Value::from(scope.as_str()));
    let parameters = php_array![
        "client" => Value::Object(client.entity.clone()),
        "user" => user.map_or(Value::Null, Value::Object),
        "redirect_uri" => redirect_uri.or(first).unwrap_or_default(),
        "redirect_uri_host" => host.map_or(Value::Null, |host| PhpString::from(host).into()),
        "scope" => scopes.join(" "),
        "scope_tokens" => PhpArray::list(tokens),
        "authorize_request" => given,
    ];
    render(
        services,
        request,
        "@Mcp/oauth/authorize.html.twig",
        parameters,
    )
}

/// `tokenAction($request)`.
fn token(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let respond = || -> Result<Response, Failure> {
        let authorization = request.with(authorization);
        refuse_useless_secret(services, request, authorization.as_deref())?;
        let server = Server::create(services)?;
        let body = parsed_body(request)?;
        let asked = TokenRequest {
            body: &body,
            authorization: authorization.as_deref(),
        };
        let headers = [
            ("Pragma", "no-cache"),
            ("Cache-Control", "no-store"),
            ("Content-Type", "application/json; charset=UTF-8"),
        ];
        Ok(json(respond(&server, &asked)?, 200, headers)?)
    };
    answer(respond(), request)
}

/// `rejectSecretFromPublicClient($request)`.
fn refuse_useless_secret(
    services: &Services,
    request: &RequestHandle,
    authorization: Option<&str>,
) -> Result<(), Failure> {
    let Some((client_id, secret)) = credentials(request, authorization)? else {
        return Ok(());
    };
    if client_id.is_empty() || secret.is_empty() {
        return Ok(());
    }
    let client = store::client(&services.database, &client_id)?;
    let client = client.map(Client::new).transpose()?;
    if client.is_some_and(|client| !client.is_confidential) {
        let hint = "Public clients must not send a client_secret.";
        return Err(OAuthError::invalid_request("client_secret", Some(hint)).into());
    }
    Ok(())
}

/// `extractTokenEndpointCredentials($request)`: the name and the secret of the
/// client.
fn credentials(
    request: &RequestHandle,
    authorization: Option<&str>,
) -> Result<Option<(String, String)>, Failure> {
    let is_basic = authorization
        .and_then(|header| header.get(..6))
        .is_some_and(|method| method.eq_ignore_ascii_case("Basic "));
    let [client_id, secret] = ["client_id", "client_secret"].map(|name| {
        request.with(|request| {
            let bag = request.request();
            bag.has(name).then(|| read(bag, name)).transpose()
        })
    });
    if !is_basic {
        return Ok(client_id?
            .map(|client_id| trim(&client_id).to_owned())
            .zip(secret?));
    }
    if !matches!(client_id, Ok(None)) || !matches!(secret, Ok(None)) {
        let hint = "Client credentials must be supplied via either HTTP Basic or the request \
                    body, not both.";
        return Err(OAuthError::invalid_request("client_id", Some(hint)).into());
    }
    let credentials = authorization.and_then(basic);
    Ok(credentials.and_then(|credentials| {
        let (client_id, secret) = credentials.split_once(':')?;
        let decoded =
            |text: &str| String::from_utf8_lossy(&urldecode(text.as_bytes())).into_owned();
        Some((trim(&decoded(client_id)).to_owned(), decoded(secret)))
    }))
}
