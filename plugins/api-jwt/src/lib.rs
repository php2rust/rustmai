//! A port of [`ApiJwtBundle`](https://github.com/backoffice-plus/kimai-apijwtbundle).
//!
//! A client of the API can use a JSON Web Token that another server signed with
//! `RS256`, such as `Keycloak`. The user is made at the first request, with the
//! settings for SAML.
//!
//! `KIMAI_APIJWT_PUBLIC_KEY` has the public key in Base64, without the first and the
//! last line of the file. Without it, the plugin does nothing.
//!
//! The PHP plugin needs changes in `security.yaml`, and then the usual tokens for
//! the API do not work with `Accept: application/json`. Here the plugin takes only
//! a token with three parts, so both kinds work. In PHP, a token that is not valid
//! gives an error page; here the answer has the status 403, as for a user who is
//! not known.

use std::env;
use std::sync::Arc;

use jsonwebtoken::errors::{Error as TokenError, ErrorKind};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, get_current_timestamp};
use kimai_rs::error::throwable;
use kimai_rs::plugin::{ApiFirewall, Metadata, Plugin};
use kimai_rs::saml;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::php_array;
use serde::Deserialize;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_matcher_interface::RequestMatcherInterface;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::exception::Class;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::user_badge::UserBadge;
use symfony_security_http::authenticator::token::PostAuthenticationToken;

const KEY: &str = "KIMAI_APIJWT_PUBLIC_KEY";
/// The dots between the header, the claims and the signature.
const DOTS: usize = 2;
const FORBIDDEN: i64 = 403;

/// The claims of a token.
#[derive(Deserialize)]
struct Claims {
    email: String,
    #[serde(default)]
    given_name: String,
    #[serde(default)]
    family_name: String,
    preferred_username: String,
    /// The time at which the token was made.
    iat: Option<f64>,
    /// The time at which the token starts, which counts more than `iat`.
    nbf: Option<f64>,
}

/// `getJwtToken($request)`, if the request has a token of this kind.
fn token(request: &Request) -> Option<String> {
    let header = |name| {
        let value = request.headers().get(name, None)?;
        Some(value.to_string_lossy().into_owned())
    };
    let accept = header("Accept")?;
    let authorization = header("Authorization")?;
    let (_, token) = authorization.split_once("Bearer ")?;
    let is_token = accept == "application/json" && token.matches('.').count() == DOTS;
    is_token.then(|| token.to_owned())
}

/// `AuthorizationHeaderRequestMatcher`.
#[derive(Debug)]
struct AuthorizationHeaderRequestMatcher;

impl RequestMatcherInterface for AuthorizationHeaderRequestMatcher {
    fn matches(&self, request: &mut Request) -> Result<bool, Throwable> {
        Ok(token(request).is_some())
    }
}

/// `JwtAuthenticator`.
struct JwtAuthenticator {
    services: Arc<Services>,
    key: DecodingKey,
}

impl JwtAuthenticator {
    /// `JWT::decode($jwtToken, $key)`.
    fn claims(&self, token: &str) -> Result<Claims, TokenError> {
        let mut rules = Validation::new(Algorithm::RS256);
        rules.leeway = 0;
        rules.validate_nbf = true;
        rules.validate_aud = false;
        rules.required_spec_claims.clear();
        let claims: Claims = decode(token, &self.key, &rules)?.claims;
        #[expect(clippy::cast_precision_loss, reason = "a time is a small number")]
        let now = get_current_timestamp() as f64;
        if claims.nbf.is_none() && claims.iat.is_some_and(|time| time > now) {
            return Err(ErrorKind::ImmatureSignature.into());
        }
        Ok(claims)
    }
}

impl AuthenticatorInterface for JwtAuthenticator {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\ApiJwtBundle\\Authenticator\\JwtAuthenticator"
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        Ok(Some(request.with(token).is_some()))
    }

    fn authenticate(&self, request: &RequestHandle) -> Result<Passport, Throwable> {
        let token = request.with(token).unwrap_or_default();
        let claims = self.claims(&token).map_err(|error| {
            tracing::warn!("a token for the API is not valid: {error}");
            throwable(Error::new(Class::BadCredentials, "The token is not valid."))
        })?;
        let email = claims.email.clone();
        let services = Arc::clone(&self.services);
        let load = move |email: &str, _: Option<&_>| {
            let attributes = [
                ("Email", email.to_owned()),
                ("FirstName", claims.given_name.clone()),
                ("LastName", claims.family_name.clone()),
            ];
            let attributes = attributes.map(|(name, value)| (name.to_owned(), vec![value]));
            let name = claims.preferred_username.clone();
            saml::find_user(&services, name, attributes.into()).map(Some)
        };
        let badge = UserBadge::with_loader(&email, load).map_err(throwable)?;
        Ok(Passport::self_validating(badge, Vec::new()))
    }

    fn create_token(&self, passport: &mut Passport, firewall: &str) -> Result<TokenRef, Throwable> {
        let user = passport.get_user().map_err(throwable)?;
        let roles = user.get_roles();
        let token = PostAuthenticationToken::new(user, firewall, roles).map_err(throwable)?;
        Ok(token.into_ref())
    }

    fn on_authentication_success(
        &self,
        _: &RequestHandle,
        _: &TokenRef,
        _: &str,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        Ok(None)
    }

    fn on_authentication_failure(
        &self,
        _: &RequestHandle,
        _: &Error,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        let answer = php_array!["message" => "onAuthenticationFailure . Invalid credentials"];
        let headers = Vec::<(&str, &str)>::new();
        let response = JsonResponse::new(answer.into(), FORBIDDEN, headers, false);
        let response = response.map(Response::from).map_err(throwable)?;
        Ok(Some(ResponseHandle::new(response)))
    }
}

/// The key as a file: `-----BEGIN PUBLIC KEY-----`.
fn public_key(text: &str) -> Result<DecodingKey, TokenError> {
    let text: String = text.split_ascii_whitespace().collect();
    let pem = format!("-----BEGIN PUBLIC KEY-----\n{text}\n-----END PUBLIC KEY-----\n");
    DecodingKey::from_rsa_pem(pem.as_bytes())
}

/// The plugin.
pub struct ApiJwt;

impl Plugin for ApiJwt {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ApiJwtBundle",
            name: "ApiJwtBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn api_firewalls(&self, services: &Arc<Services>) -> Result<Vec<ApiFirewall>, Throwable> {
        let key = env::var(KEY).unwrap_or_default();
        if key.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![ApiFirewall {
            matcher: Arc::new(AuthorizationHeaderRequestMatcher),
            authenticator: Arc::new(JwtAuthenticator {
                services: Arc::clone(services),
                key: public_key(&key).map_err(throwable)?,
            }),
        }])
    }
}
