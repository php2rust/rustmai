//! `Client/ReviewRequestClient.php` and `Client/ReviewRequestResult.php`: the
//! requests to Grades.com.

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use serde_json::Value as Json;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::http_client::HttpClient;

const BASE_URL: &str = "https://app.grades.com/api/v1";
/// Another address in place of [`BASE_URL`], for a test.
const URL_VARIABLE: &str = "GRADES_REVIEWS_URL";
const USER_AGENT: &str = concat!("GradesReviews-Rustmai/", env!("CARGO_PKG_VERSION"));
/// In seconds.
const TIMEOUT: f64 = 5.0;
const LONGEST_REQUEST: f64 = 10.0;
/// `HttpClient::create()`: the values of Symfony.
const MAX_CONNECTIONS: i64 = 6;
const MAX_PUSHES: i64 = 50;
const NAME_LENGTH: usize = 255;
const CODE_LENGTH: usize = 64;
const MAX_PAGES: usize = 5;
const PAGE_LENGTH: i64 = 100;
/// The lengths of the parts of an id.
const UUID: [usize; 5] = [8, 4, 4, 4, 12];
const CONFLICT: i64 = 409;
/// Grades.com answers with these codes when it does not want to send a request.
const SKIP_CODES: [&str; 7] = [
    "opted_out",
    "no_channel",
    "recently_requested",
    "already_reviewed",
    "own_staff",
    "campaign_archived",
    "review_page_disabled",
];

/// `isValidUuid($value)`.
pub(crate) fn is_valid_uuid(value: &str) -> bool {
    let parts = value.split('-');
    let is_hexadecimal = |part: &str| part.bytes().all(|letter| letter.is_ascii_hexdigit());
    parts.clone().all(is_hexadecimal) && parts.map(str::len).eq(UUID)
}

pub(crate) fn is_email(value: &str) -> bool {
    let address = filter_var(&value.into(), FILTER_VALIDATE_EMAIL, &Value::Null);
    address.is_ok_and(|address| address.is_truthy())
}

/// `ReviewRequestResult`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// `queued`, `existing`, `skipped` or `failed`.
    pub(crate) name: &'static str,
    pub(crate) status: i64,
    pub(crate) code: Option<String>,
}

const FAILED: &str = "failed";

impl Outcome {
    pub(crate) fn has_failed(&self) -> bool {
        self.name == FAILED
    }

    /// What an answer means.
    fn of(status: i64, body: &Json) -> Self {
        if matches!(status, 200..=202) {
            let existing = &body["meta"]["existing"];
            let is_new = matches!(existing, Json::Null | Json::Bool(false)) || existing == 0;
            let name = if is_new { "queued" } else { "existing" };
            return Self {
                name,
                status,
                code: None,
            };
        }
        let code = body["code"].as_str();
        let code = code.map(|code| code.chars().take(CODE_LENGTH).collect::<String>());
        let is_skipped = code
            .as_deref()
            .is_some_and(|code| SKIP_CODES.contains(&code));
        if status == CONFLICT && is_skipped {
            return Self {
                name: "skipped",
                status,
                code,
            };
        }
        let redirect = matches!(status, 300..=399).then(|| "redirect".to_owned());
        Self {
            name: FAILED,
            status,
            code: code.or(redirect),
        }
    }
}

/// The status and the JSON of an answer.
fn request(method: &str, path: &str, key: &str, options: PhpArray) -> Result<(i64, Json), String> {
    let base = std::env::var(URL_VARIABLE).unwrap_or_else(|_| BASE_URL.to_owned());
    let mut options = options;
    let headers = php_array![
        "Authorization" => format!("Bearer {key}"),
        "Accept" => "application/json",
        "User-Agent" => USER_AGENT,
    ];
    options.insert("headers", headers.into());
    options.insert("timeout", TIMEOUT.into());
    // The key goes to no other address.
    options.insert("max_redirects", 0.into());
    let client = HttpClient::create(PhpArray::new(), MAX_CONNECTIONS, MAX_PUSHES);
    let response = client
        .and_then(|client| client.request(method, format!("{base}{path}").as_bytes(), options))
        .map_err(|error| error.to_string())?;
    let status = response
        .get_status_code()
        .map_err(|error| error.to_string())?;
    let body = response
        .get_content(false)
        .map_err(|error| error.to_string())?;
    Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
}

/// A valid key, or none.
fn valid_key(key: &str) -> Option<&str> {
    let key = key.trim();
    (!key.is_empty() && !key.contains(['\r', '\n'])).then_some(key)
}

/// `send($apiKey, $businessUuid, $email, $name, $externalRef)`. No result says
/// that the values are not valid.
pub(crate) fn send(
    key: &str,
    business: &str,
    email: &str,
    name: Option<&str>,
    reference: &str,
) -> Option<Outcome> {
    let key = valid_key(key)?;
    let mut contact = php_array!["email" => email];
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
        let name: String = name.chars().take(NAME_LENGTH).collect();
        contact.insert("name", name.into());
    }
    let options = php_array![
        "json" => php_array![
            "contact" => contact,
            "channels" => php_array!["email"],
            "external_ref" => reference,
        ],
        "max_duration" => LONGEST_REQUEST,
    ];
    let path = format!("/companies/{}/review-requests", business.to_lowercase());
    Some(match request("POST", &path, key, options) {
        Ok((status, body)) => Outcome::of(status, &body),
        Err(_) => Outcome {
            name: FAILED,
            status: 0,
            code: Some("network".to_owned()),
        },
    })
}

/// A company in Grades.com.
pub(crate) struct Business {
    pub(crate) id: String,
    pub(crate) name: String,
}

impl Business {
    fn of(row: &Json) -> Option<Self> {
        let id = row["uuid"].as_str().filter(|id| is_valid_uuid(id))?;
        let mut name = row["name"].as_str().unwrap_or(id).to_owned();
        let place = row["location_nickname"].as_str();
        if let Some(place) = place.filter(|place| !place.is_empty()) {
            name = format!("{name} ({place})");
        }
        Some(Self {
            id: id.to_owned(),
            name,
        })
    }
}

/// `listBusinesses($apiKey)`: those that the key can read. An error is a text
/// without the key.
pub(crate) fn businesses(key: &str) -> Result<Vec<Business>, String> {
    let key = valid_key(key).ok_or("A Grades.com API key is required.")?;
    let mut businesses = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut query = php_array!["limit" => PAGE_LENGTH];
        if let Some(cursor) = cursor {
            query.insert("cursor", cursor.into());
        }
        let answer = request("GET", "/companies", key, php_array!["query" => query]);
        let (status, body) = answer.map_err(|_| "Could not reach Grades.com.")?;
        match status {
            200 => {}
            401 | 403 => return Err("Grades.com did not accept the API key.".to_owned()),
            _ => return Err(format!("Grades.com answered with HTTP {status}.")),
        }
        let rows = body["data"].as_array().into_iter().flatten();
        businesses.extend(rows.filter_map(Business::of));
        let next = body["meta"]["next_cursor"].as_str();
        let next = next.filter(|next| !next.is_empty());
        let has_more = php_value(&body["meta"]["has_more"]).is_truthy();
        cursor = next.filter(|_| has_more).map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    Ok(businesses)
}
