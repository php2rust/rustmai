//! `Exception/OAuthServerException.php`: a refusal with its answer.

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::url::http_build_query;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

/// A refusal in the words of the protocol.
#[derive(Debug)]
pub(super) struct OAuthError {
    message: String,
    kind: &'static str,
    status: i64,
    hint: Option<String>,
    /// The client gets the refusal at this address.
    redirect_uri: Option<String>,
}

/// Why a request has no result.
pub(super) enum Failure {
    OAuth(OAuthError),
    Other(Throwable),
}

impl From<OAuthError> for Failure {
    fn from(error: OAuthError) -> Self {
        Self::OAuth(error)
    }
}

impl From<Thrown> for Failure {
    fn from(error: Thrown) -> Self {
        Self::Other(throwable(error))
    }
}

impl From<Throwable> for Failure {
    fn from(error: Throwable) -> Self {
        Self::Other(error)
    }
}

impl OAuthError {
    fn new(message: &str, kind: &'static str, status: i64) -> Self {
        Self {
            message: message.to_owned(),
            kind,
            status,
            hint: None,
            redirect_uri: None,
        }
    }

    fn with_hint(self, hint: impl Into<String>) -> Self {
        Self {
            hint: Some(hint.into()),
            ..self
        }
    }

    /// `invalidRequest($parameter, $hint)`.
    pub(super) fn invalid_request(parameter: &str, hint: Option<&str>) -> Self {
        let hint = hint.map_or_else(
            || format!("Check the `{parameter}` parameter"),
            str::to_owned,
        );
        let message = "The request is missing a required parameter, includes an invalid parameter \
                       value, includes a parameter more than once, or is otherwise malformed.";
        Self::new(message, "invalid_request", 400).with_hint(hint)
    }

    /// `unsupportedGrantType()`.
    pub(super) fn unsupported_grant_type() -> Self {
        let message = "The authorization grant type is not supported by the authorization server.";
        Self::new(message, "unsupported_grant_type", 400)
            .with_hint("Check that all required parameters have been provided")
    }

    /// `invalidClient($request)`.
    pub(super) fn invalid_client() -> Self {
        Self::new("Client authentication failed", "invalid_client", 401)
    }

    /// `invalidScope($scope, $redirectUri)`.
    pub(super) fn invalid_scope(scope: &str, redirect_uri: Option<&str>) -> Self {
        let scope = htmlspecialchars(scope.as_bytes());
        let scope = String::from_utf8_lossy(&scope);
        let message = "The requested scope is invalid, unknown, or malformed";
        Self {
            redirect_uri: redirect_uri.map(str::to_owned),
            ..Self::new(message, "invalid_scope", 400)
                .with_hint(format!("Check the `{scope}` scope"))
        }
    }

    /// `invalidRefreshToken($hint)`.
    pub(super) fn invalid_refresh_token(hint: &str) -> Self {
        Self::new("The refresh token is invalid.", "invalid_grant", 400).with_hint(hint)
    }

    /// `invalidGrant($hint)`.
    pub(super) fn invalid_grant(hint: &str) -> Self {
        let message = "The provided authorization grant (e.g., authorization code, resource owner \
                       credentials) or refresh token is invalid, expired, revoked, does not match \
                       the redirection URI used in the authorization request, or was issued to \
                       another client.";
        Self::new(message, "invalid_grant", 400).with_hint(hint)
    }

    /// `serverError($hint)`.
    pub(super) fn server_error(hint: &str) -> Self {
        let message = format!(
            "The authorization server encountered an unexpected condition which prevented it from \
             fulfilling the request: {hint}"
        );
        Self::new(&message, "server_error", 500)
    }

    /// `accessDenied($hint, $redirectUri)`.
    pub(super) fn access_denied(hint: &str, redirect_uri: String) -> Self {
        let message = "The resource owner or authorization server denied the request.";
        Self {
            redirect_uri: Some(redirect_uri),
            ..Self::new(message, "access_denied", 401).with_hint(hint)
        }
    }

    /// `oauthExceptionResponse($exception, $context)`.
    pub(super) fn answer(self, request: &RequestHandle) -> Result<Response, Throwable> {
        tracing::warn!(
            error = self.kind,
            status = self.status,
            "The sign-in of an MCP client failed"
        );
        let mut payload = php_array![
            "error" => self.kind,
            "error_description" => self.message,
        ];
        if let Some(hint) = self.hint {
            payload.insert("hint", hint.into());
        }
        if let Some(uri) = self.redirect_uri {
            return redirect(&uri, &payload);
        }
        let authorization = request.with(authorization).unwrap_or_default();
        if self.kind == "invalid_client" && !authorization.is_empty() {
            let is_bearer = authorization.starts_with("Bearer");
            let scheme = if is_bearer { "Bearer" } else { "Basic" };
            let scheme = format!("{scheme} realm=\"OAuth\"");
            let headers = [TYPE, ("WWW-Authenticate", scheme.as_str())];
            return json(payload, self.status, headers);
        }
        json(payload, self.status, [TYPE])
    }
}

const TYPE: (&str, &str) = ("Content-Type", "application/json");

/// An answer with the text of `json_encode($data)`.
pub(super) fn json<const N: usize>(
    data: PhpArray,
    status: i64,
    headers: [(&str, &str); N],
) -> Result<Response, Throwable> {
    const DEPTH: usize = 512;
    let text = encode(&data.into(), 0, DEPTH).ok();
    let text = text.and_then(|encoded| encoded.json);
    let text = text.unwrap_or_else(|| "JSON encoding of payload failed".to_owned());
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(text), status, headers).map_err(throwable)
}

/// The header `Authorization`.
pub(crate) fn authorization(request: &Request) -> Option<String> {
    let header = request.headers().get("Authorization", None)?;
    Some(header.to_string_lossy().into_owned())
}

/// `makeRedirectUri($uri, $params)`.
pub(super) fn with_query(uri: &str, parameters: &PhpArray) -> String {
    let separator = if uri.contains('?') { '&' } else { '?' };
    let query = http_build_query(parameters, b"&").unwrap_or_default();
    format!("{uri}{separator}{}", String::from_utf8_lossy(&query))
}

/// An empty answer that sends the browser to an address of the client.
pub(super) fn redirect(uri: &str, parameters: &PhpArray) -> Result<Response, Throwable> {
    let location = with_query(uri, parameters);
    let headers = ResponseHeaderBag::new([("Location", location.as_str())]);
    Response::new(None::<&str>, 302, headers.map_err(throwable)?).map_err(throwable)
}
