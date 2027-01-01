//! `Common/Stripe/StripeClientFactory.php`: the requests to Stripe, which the
//! PHP plugin makes with the package `stripe/stripe-php`. Four kinds of them
//! need no package for the whole API.

use kimai_rs::http_client;
use php2rs_compatibility_tools::value::url::urlencode;
use php2rs_compatibility_tools::value::{PhpArray, Value as PhpValue, php_array};
use serde_json::Value;
use symfony_http_client::Result as Answer;
use symfony_http_client::contracts::HttpClientInterface as _;

use crate::outcome::{Outcome, Report};

const ADDRESS: &str = "https://api.stripe.com/v1/";
const USER_AGENT: &str =
    "kimai-stripe-connector (https://github.com/wesley-dean/kimai-stripe-connector)";
/// The version of the API that `stripe/stripe-php` 21.3 uses.
const API_VERSION: &str = "2026-08-26.dahlia";
/// The time limits of `stripe/stripe-php`, in seconds.
const TIMEOUT: i64 = 80;
const LIST_LIMIT: i64 = 100;

const UNAUTHORIZED: i64 = 401;
const FORBIDDEN: i64 = 403;
const REQUEST_TIMEOUT: i64 = 408;
const CONFLICT: i64 = 409;
const TOO_MANY_REQUESTS: i64 = 429;
const FIRST_SERVER_ERROR: i64 = 500;

/// Why there is no answer that the plugin can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// `ApiConnectionException`: no connection, or it ended.
    Connection,
    /// `ApiErrorException`: Stripe says what is wrong.
    Refused(i64),
    /// `UnexpectedValueException`: the answer is not from the API.
    Unusable,
}

impl Failure {
    /// If Stripe possibly did what the request asked for.
    pub(crate) const fn is_uncertain(self) -> bool {
        match self {
            Self::Connection | Self::Unusable => true,
            Self::Refused(status) => status >= FIRST_SERVER_ERROR,
        }
    }

    /// `apiFailure($message, $exception)`, or `unusable` as the text for an
    /// answer that is not from the API.
    pub(crate) fn report(self, refused: &str, unusable: &str) -> Report {
        match self {
            Self::Unusable => Report::new(Outcome::InternalError, unusable),
            Self::Connection => Report::new(Outcome::Retryable, refused),
            Self::Refused(status) => {
                let outcome = match status {
                    UNAUTHORIZED | FORBIDDEN => Outcome::ConfigurationError,
                    REQUEST_TIMEOUT | CONFLICT | TOO_MANY_REQUESTS | FIRST_SERVER_ERROR.. => {
                        Outcome::Retryable
                    }
                    _ => Outcome::InternalError,
                };
                Report::new(outcome, refused)
            }
        }
    }
}

/// The client with the key of the settings.
pub(crate) struct Stripe {
    key: String,
}

impl Stripe {
    pub(crate) const fn new(key: String) -> Self {
        Self { key }
    }

    /// The status and the content of an answer.
    fn send(method: &str, path: &str, options: PhpArray) -> Answer<(i64, Vec<u8>)> {
        let address = format!("{ADDRESS}{path}");
        let response = http_client::create()?.request(method, address.as_bytes(), options)?;
        Ok((
            response.get_status_code()?,
            response.get_content(false)?.as_bytes().to_vec(),
        ))
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        mut options: PhpArray,
        mut headers: PhpArray,
    ) -> Result<Value, Failure> {
        headers.insert("Stripe-Version", API_VERSION.into());
        headers.insert("User-Agent", USER_AGENT.into());
        options.insert("headers", headers.into());
        options.insert("auth_bearer", self.key.as_str().into());
        options.insert("timeout", TIMEOUT.into());
        options.insert("max_duration", TIMEOUT.into());
        options.insert("max_redirects", 0.into());
        let (status, content) = Self::send(method, path, options).map_err(|error| {
            tracing::warn!("no answer from Stripe: {error}");
            Failure::Connection
        })?;
        let data: Value = serde_json::from_slice(&content).map_err(|_| Failure::Unusable)?;
        if (200..300).contains(&status) {
            return Ok(data);
        }
        let error = data.get("error").filter(|error| !error.is_null());
        let Some(error) = error else {
            return Err(Failure::Unusable);
        };
        let message = error.get("message").unwrap_or(error);
        tracing::warn!("Stripe refused a request with the status {status}: {message}");
        Err(Failure::Refused(status))
    }

    /// `retrieve($id)`.
    pub(crate) fn get(&self, kind: &str, id: &str) -> Result<Value, Failure> {
        let id = urlencode(id.as_bytes());
        let path = format!("{kind}/{}", String::from_utf8_lossy(&id));
        self.request("GET", &path, PhpArray::new(), PhpArray::new())
    }

    /// `create($params, $options)` and `update($id, $params)`.
    pub(crate) fn post(
        &self,
        path: &str,
        body: PhpArray,
        idempotency_key: Option<&str>,
    ) -> Result<Value, Failure> {
        let mut headers = PhpArray::new();
        if let Some(key) = idempotency_key {
            headers.insert("Idempotency-Key", key.into());
        }
        self.request("POST", path, php_array!["body" => body], headers)
    }

    /// `deactivatePaymentLink()` needs the path of one object.
    pub(crate) fn update(&self, kind: &str, id: &str, body: PhpArray) -> Result<Value, Failure> {
        let id = urlencode(id.as_bytes());
        let path = format!("{kind}/{}", String::from_utf8_lossy(&id));
        self.post(&path, body, None)
    }

    /// `all($params)` with `autoPagingIterator()`: the objects of all pages.
    pub(crate) fn all(&self, kind: &str, mut filters: PhpArray) -> Result<Vec<Value>, Failure> {
        filters.insert("limit", LIST_LIMIT.into());
        let mut found = Vec::new();
        loop {
            let options = php_array!["query" => PhpValue::from(filters.clone())];
            let mut page = self.request("GET", kind, options, PhpArray::new())?;
            let has_more = page.get("has_more").and_then(Value::as_bool);
            if page.get("object").and_then(Value::as_str) != Some("list") {
                return Err(Failure::Unusable);
            }
            let Some(Value::Array(objects)) = page.get_mut("data").map(Value::take) else {
                return Err(Failure::Unusable);
            };
            let last = objects.last().and_then(|object| object.get("id"));
            let last = last.and_then(Value::as_str).map(str::to_owned);
            found.extend(objects);
            match last.filter(|_| has_more == Some(true)) {
                Some(last) => {
                    filters.insert("starting_after", last.into());
                }
                None => return Ok(found),
            }
        }
    }
}
