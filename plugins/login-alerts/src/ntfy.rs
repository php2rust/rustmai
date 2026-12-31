//! The request to the server with `ntfy`. The server writes the message from a
//! template and the JSON values.

use std::env;

use php2rs_compatibility_tools::value::url::{QueryEncoding, http_build_query_with, rawurlencode};
use php2rs_compatibility_tools::value::{Value, php_array};
use serde_json::json;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::http_client::HttpClient;

const USER: &str = "User: {{.user}}\n";
const FROM: &str = "{{if .ip}}From: {{.ip}} ({{.network}})\n{{end}}";
const ATTEMPTS: &str = "{{if gt .attempts 1.0}}Attempts in 10 min: {{.attempts}}\n{{end}}";
const REASON: &str = "Reason: {{.reason}}\n";
const CLIENT: &str = "Client: {{.client}}\n";
const FOOTER: &str = "\n\u{1F552} {{now | date \"2006-01-02 15:04\"}}";
/// From this attempt, the message has another symbol.
const MANY: i64 = 5;
/// The default of Symfony for connections to one host.
const MAX_CONNECTIONS: i64 = 6;
const MAX_PUSHES: i64 = 50;

/// What was wrong.
pub(crate) enum Kind {
    Password { reason: String },
    TwoFactor,
}

impl Kind {
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Password { .. } => "password",
            Self::TwoFactor => "2fa",
        }
    }

    const fn title(&self) -> &'static str {
        match self {
            Self::Password { .. } => "Rustmai: failed login",
            Self::TwoFactor => "Rustmai: wrong 2FA code",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Password { .. } => [USER, FROM, ATTEMPTS, REASON, CLIENT, FOOTER].concat(),
            Self::TwoFactor => {
                let start = "The password was right, the 2FA code was not.\n";
                [start, USER, FROM, ATTEMPTS, CLIENT, FOOTER].concat()
            }
        }
    }
}

/// A sign-in that failed.
pub(crate) struct Alert {
    pub(crate) kind: Kind,
    pub(crate) user: String,
    pub(crate) address: String,
    pub(crate) is_local: bool,
    pub(crate) client: String,
    pub(crate) attempts: i64,
}

impl Alert {
    /// The values for the template.
    fn values(&self) -> String {
        let network = if self.is_local {
            "local network"
        } else {
            "internet"
        };
        let mut values = json!({
            "user": self.user,
            "ip": self.address,
            "network": network,
            "client": self.client,
            "attempts": self.attempts,
        });
        if let Kind::Password { reason } = &self.kind {
            values["reason"] = json!(reason);
        }
        values.to_string()
    }

    fn tag(&self) -> &'static str {
        if matches!(self.kind, Kind::TwoFactor) || self.attempts >= MANY {
            "rotating_light"
        } else {
            "warning"
        }
    }
}

/// The server and the topic.
pub(crate) struct Server {
    url: String,
    topic: String,
    token: String,
    icon: String,
}

impl Server {
    /// The server of the environment variables, if there is one.
    pub(crate) fn from_environment() -> Option<Self> {
        let read = |name| env::var(name).unwrap_or_default();
        let url = read("LOGIN_ALERTS_NTFY_URL");
        let url = url.trim_end_matches('/');
        let topic = env::var("LOGIN_ALERTS_NTFY_TOPIC").ok();
        let topic = topic.filter(|topic| !topic.is_empty());
        (!url.is_empty()).then(|| Self {
            url: url.to_owned(),
            topic: topic.unwrap_or_else(|| "kimai-alerts".to_owned()),
            token: read("LOGIN_ALERTS_NTFY_TOKEN"),
            icon: read("LOGIN_ALERTS_NTFY_ICON"),
        })
    }

    fn address(&self, alert: &Alert) -> Vec<u8> {
        let mut query = php_array![
            "tpl" => "1",
            "t" => alert.kind.title(),
            "m" => alert.kind.message(),
            "ta" => alert.tag(),
            "p" => "4",
        ];
        if !self.icon.is_empty() {
            query.insert("icon", self.icon.as_str().into());
        }
        let query = http_build_query_with(&query, b"&", QueryEncoding::Rfc3986);
        let topic = rawurlencode(self.topic.as_bytes());
        let query = query.unwrap_or_default();
        [self.url.as_bytes(), b"/", &topic, b"?", &query].concat()
    }

    /// Sends the message and reads the answer.
    pub(crate) fn send(&self, alert: &Alert) -> Result<(), String> {
        let mut headers = php_array!["Content-Type" => "application/json"];
        if !self.token.is_empty() {
            headers.insert("Authorization", format!("Bearer {}", self.token).into());
        }
        let options = php_array![
            "headers" => headers,
            "body" => alert.values(),
            "timeout" => Value::Int(3),
        ];
        HttpClient::create(php_array![], MAX_CONNECTIONS, MAX_PUSHES)
            .and_then(|client| client.request("POST", &self.address(alert), options))
            .and_then(|response| response.get_status_code())
            .map_or_else(|error| Err(error.to_string()), |_| Ok(()))
    }
}
