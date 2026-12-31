//! `Service/GoogleApiClient.php`, `Service/GoogleApiException.php` and
//! `Service/PluginConfiguration.php`: the requests to Google.

use std::env;

use kimai_rs::doctrine::entity::{read_text, text, write};
use kimai_rs::http_client;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::url::{http_build_query, rawurlencode};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;

use crate::account::{expires_at, set_expires_in};
use crate::encryptor::Encryptor;
use crate::rules::trim;

/// The settings, which can also be variables of the environment.
pub(crate) const CLIENT_ID: &str = "google_calendar.client_id";
pub(crate) const CLIENT_SECRET: &str = "google_calendar.client_secret";
const CLIENT_ID_VARIABLE: &str = "GOOGLE_CALENDAR_CLIENT_ID";
const CLIENT_SECRET_VARIABLE: &str = "GOOGLE_CALENDAR_CLIENT_SECRET";

const SCOPES: &str = "openid email https://www.googleapis.com/auth/calendar.readonly \
                      https://www.googleapis.com/auth/tasks.readonly";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const CALENDAR_URL: &str = "https://www.googleapis.com/calendar/v3";
const TASKS_URL: &str = "https://tasks.googleapis.com/tasks/v1";

/// `DateTimeInterface::RFC3339`.
const RFC3339: &str = "Y-m-d\\TH:i:sP";
/// Times in seconds.
const TIMEOUT: i64 = 30;
const HOUR: i64 = 3600;
/// A token with less time than this gets a successor.
const RESERVE: i64 = 60;
const UNAUTHORIZED: i64 = 401;
const FIRST_ERROR: i64 = 400;

/// `GoogleApiException`: the key of its text and the values for it.
pub(crate) struct Refusal {
    pub(crate) key: &'static str,
    pub(crate) values: PhpArray,
    /// The user must connect again.
    pub(crate) loses_access: bool,
}

impl Refusal {
    fn new(key: &'static str) -> Self {
        Self {
            key,
            values: PhpArray::new(),
            loses_access: false,
        }
    }

    fn with_message(key: &'static str, message: &str) -> Self {
        Self {
            values: php_array!["%message%" => message],
            ..Self::new(key)
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "`map_err` gives the error by value"
    )]
    fn unreachable(error: Exception) -> Self {
        let message = error.message().to_string_lossy();
        Self::with_message("gcal.error_unreachable", &message)
    }
}

/// Why a step does not go on.
pub(crate) enum Stop {
    Google(Refusal),
    Other(Thrown),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Google(refusal)
    }
}

impl From<Thrown> for Stop {
    fn from(thrown: Thrown) -> Self {
        Self::Other(thrown)
    }
}

/// `$data[$name] ?? null`.
pub(crate) fn item(data: &Value, name: &str) -> Value {
    let Value::Array(data) = data else {
        return Value::Null;
    };
    data.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// The text of a place in an answer, if it is there.
pub(crate) fn text_of(data: &Value, name: &str) -> Option<String> {
    match item(data, name) {
        Value::Array(_) => None,
        value => text(&value),
    }
}

/// `$data[$name] ?? false` as a condition.
pub(crate) fn is_on(data: &Value, name: &str) -> bool {
    item(data, name).is_truthy()
}

/// A part of an address.
fn encoded(part: &str) -> String {
    String::from_utf8_lossy(&rawurlencode(part.as_bytes())).into_owned()
}

/// A setting, or else a variable of the environment.
fn setting(services: &Services, name: &str, variable: &str) -> Option<String> {
    let stored = text(&services.configuration.find(name));
    let filled = |value: String| Some(trim(&value).to_owned()).filter(|value| !value.is_empty());
    let stored = stored.and_then(filled);
    stored.or_else(|| env::var(variable).ok().and_then(filled))
}

/// `isConfigured()`: the id and the secret of the program at Google.
fn credentials(services: &Services) -> Option<(String, String)> {
    let id = setting(services, CLIENT_ID, CLIENT_ID_VARIABLE)?;
    Some((
        id,
        setting(services, CLIENT_SECRET, CLIENT_SECRET_VARIABLE)?,
    ))
}

/// The requests for the user of one account.
pub(crate) struct Client<'a> {
    credentials: Option<(String, String)>,
    encryptor: Encryptor,
    account: &'a Object,
}

/// `isConfigured()`.
pub(crate) fn is_configured(services: &Services) -> bool {
    credentials(services).is_some()
}

/// `getAuthorizationUrl($redirectUri, $state)`.
pub(crate) fn authorization_url(services: &Services, address: &str, state: &str) -> String {
    let (id, _) = credentials(services).unwrap_or_default();
    let query = php_array![
        "client_id" => id,
        "redirect_uri" => address,
        "response_type" => "code",
        "scope" => SCOPES,
        "access_type" => "offline",
        "include_granted_scopes" => "true",
        "prompt" => "consent",
        "state" => state,
    ];
    let query = http_build_query(&query, b"&").unwrap_or_default();
    format!("{AUTH_URL}?{}", String::from_utf8_lossy(&query))
}

/// The status and the data of an answer.
fn send(method: &str, url: &str, options: PhpArray) -> Result<(i64, Value), Refusal> {
    let client = http_client::create().map_err(Refusal::unreachable)?;
    let response = client.request(method, url.as_bytes(), options);
    let response = response.map_err(Refusal::unreachable)?;
    let status = response.get_status_code().map_err(Refusal::unreachable)?;
    let data = response.to_array(false).map_err(Refusal::unreachable)?;
    Ok((status, Value::Array(data)))
}

impl<'a> Client<'a> {
    pub(crate) fn new(services: &Services, account: &'a Object) -> Self {
        Self {
            credentials: credentials(services),
            encryptor: Encryptor::new(services.secret()),
            account,
        }
    }

    /// A token of the account.
    fn stored(&self, property: &str) -> Result<String, Thrown> {
        Ok(self.encryptor.decrypt(&read_text(self.account, property)?))
    }

    /// `tokenRequest($params)`: the answer and its access token.
    fn token(&self, mut parameters: PhpArray) -> Result<(Value, String), Refusal> {
        let Some((id, secret)) = &self.credentials else {
            return Err(Refusal::new("gcal.not_configured"));
        };
        parameters.insert("client_id", id.as_str().into());
        parameters.insert("client_secret", secret.as_str().into());
        let options = php_array!["body" => parameters, "timeout" => TIMEOUT];
        let (status, data) = send("POST", TOKEN_URL, options)?;
        let token = text_of(&data, "access_token").filter(|token| !token.is_empty());
        if let Some(token) = token.filter(|_| status < FIRST_ERROR) {
            return Ok((data, token));
        }
        let error = text_of(&data, "error").unwrap_or_else(|| "unknown_error".to_owned());
        let message = text_of(&data, "error_description");
        let message = message.as_deref().unwrap_or(&error);
        Err(Refusal {
            loses_access: error == "invalid_grant",
            ..Refusal::with_message("gcal.error_authorization", message)
        })
    }

    /// `storeAccessToken($account, $token)`.
    fn keep(&self, data: &Value, token: &str) -> Result<(), Thrown> {
        let token = self.encryptor.encrypt(token)?;
        write(self.account, "accessToken", token.into())?;
        let seconds = item(data, "expires_in");
        let seconds = if seconds.is_null() {
            HOUR
        } else {
            to_int(&seconds)
        };
        set_expires_in(self.account, seconds)
    }

    /// `getAccessToken($account)`: the stored token, or a new one.
    fn access_token(&self) -> Result<String, Stop> {
        let token = self.stored("accessToken")?;
        let limit = DateTimeImmutable::now().get_timestamp() + RESERVE;
        let lasts = expires_at(self.account)?.is_some_and(|time| time.get_timestamp() > limit);
        if !token.is_empty() && lasts {
            return Ok(token);
        }
        let refresh_token = self.stored("refreshToken")?;
        if refresh_token.is_empty() {
            return Err(Stop::Google(Refusal {
                loses_access: true,
                ..Refusal::new("gcal.error_not_connected")
            }));
        }
        let (data, token) = self.token(php_array![
            "refresh_token" => refresh_token,
            "grant_type" => "refresh_token",
        ])?;
        self.keep(&data, &token)?;
        Ok(token)
    }

    /// `request($account, 'GET', $url, $query)`.
    fn get(&self, url: &str, query: PhpArray) -> Result<Value, Stop> {
        let options = php_array![
            "query" => query,
            "auth_bearer" => self.access_token()?,
            "timeout" => TIMEOUT,
        ];
        let (status, data) = send("GET", url, options)?;
        if status < FIRST_ERROR {
            return Ok(data);
        }
        let message = text_of(&item(&data, "error"), "message")
            .or_else(|| text_of(&data, "error_description"))
            .unwrap_or_else(|| format!("HTTP {status}"));
        Err(Stop::Google(Refusal {
            loses_access: status == UNAUTHORIZED,
            ..Refusal::with_message("gcal.error_api", &message)
        }))
    }

    /// `paginate($account, $url, $query)`: the items of all pages.
    fn all(&self, url: &str, mut query: PhpArray) -> Result<Vec<Value>, Stop> {
        let mut items = Vec::new();
        loop {
            let page = self.get(url, query.clone())?;
            if let Value::Array(list) = item(&page, "items") {
                items.extend(list.values().cloned());
            }
            let next = item(&page, "nextPageToken");
            if next.is_null() {
                return Ok(items);
            }
            query.insert("pageToken", next);
        }
    }

    /// `authorize($account, $code, $redirectUri)`: gets the tokens for a code.
    pub(crate) fn authorize(&self, code: &str, address: &str) -> Result<(), Stop> {
        let (data, token) = self.token(php_array![
            "code" => code,
            "redirect_uri" => address,
            "grant_type" => "authorization_code",
        ])?;
        let refresh_token = text_of(&data, "refresh_token").filter(|token| !token.is_empty());
        let Some(refresh_token) = refresh_token else {
            return Err(Refusal::new("gcal.error_no_refresh_token").into());
        };
        let refresh_token = self.encryptor.encrypt(&refresh_token)?;
        write(self.account, "refreshToken", refresh_token.into())?;
        self.keep(&data, &token)?;
        match self.get(USERINFO_URL, PhpArray::new()) {
            Ok(information) => {
                let email = text_of(&information, "email");
                Ok(write(
                    self.account,
                    "googleEmail",
                    email.map_or(Value::Null, Value::from),
                )?)
            }
            // The page can do without the address.
            Err(Stop::Google(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// `revoke($account)`. An error has no effect: the account loses its
    /// tokens here in all cases.
    pub(crate) fn revoke(&self) -> Result<(), Thrown> {
        let token = self.stored("refreshToken")?;
        if token.is_empty() {
            return Ok(());
        }
        let options = php_array!["body" => php_array!["token" => token]];
        let answer = http_client::create()
            .and_then(|client| client.request("POST", REVOKE_URL.as_bytes(), options))
            .and_then(|response| response.get_status_code());
        if let Err(error) = answer {
            tracing::debug!("Google did not revoke the access: {error}");
        }
        Ok(())
    }

    /// `listCalendars($account)`.
    pub(crate) fn calendars(&self) -> Result<Vec<Value>, Stop> {
        let url = format!("{CALENDAR_URL}/users/me/calendarList");
        self.all(&url, php_array!["minAccessRole" => "reader"])
    }

    /// `listEvents($account, $from, $until)`: the events of a period, each
    /// repetition on its own.
    pub(crate) fn events(
        &self,
        from: &DateTimeImmutable,
        until: &DateTimeImmutable,
    ) -> Result<Vec<Value>, Stop> {
        let calendar = encoded(&read_text(self.account, "calendarId")?);
        let url = format!("{CALENDAR_URL}/calendars/{calendar}/events");
        let query = php_array![
            "timeMin" => from.format(RFC3339),
            "timeMax" => until.format(RFC3339),
            "singleEvents" => "true",
            "orderBy" => "startTime",
            "maxResults" => 250,
        ];
        self.all(&url, query)
    }

    /// `listTaskLists($account)` and `listCompletedTasks()` for each list.
    pub(crate) fn tasks(
        &self,
        from: &DateTimeImmutable,
        until: &DateTimeImmutable,
    ) -> Result<Vec<Value>, Stop> {
        let lists = format!("{TASKS_URL}/users/@me/lists");
        let mut tasks = Vec::new();
        for list in self.all(&lists, php_array!["maxResults" => 100])? {
            let list = encoded(&text_of(&list, "id").unwrap_or_default());
            let url = format!("{TASKS_URL}/lists/{list}/tasks");
            let query = php_array![
                "completedMin" => from.format(RFC3339),
                "completedMax" => until.format(RFC3339),
                "showCompleted" => "true",
                "showHidden" => "true",
                "maxResults" => 100,
            ];
            tasks.extend(self.all(&url, query)?);
        }
        Ok(tasks)
    }
}
