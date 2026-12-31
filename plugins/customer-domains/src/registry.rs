//! `Domain/Registry.php`: asks the registry of a domain when it expires.

use std::env;

use indexmap::IndexMap;
use kimai_rs::{constants, http_client};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use serde_json::Value as Json;
use symfony_http_client::Result;
use symfony_http_client::contracts::HttpClientInterface as _;

/// The list, kept by IANA, of the registry that answers for each ending.
const LIST: &str = "https://data.iana.org/rdap/dns.json";
/// The variable with the address of another list, only for tests.
const OTHER_LIST: &str = "CUSTOMER_DOMAINS_REGISTRIES";
const TIMEOUT: i64 = 8;
const OK: i64 = 200;
/// The answers about a name that is no domain.
const NO_DOMAIN: [i64; 4] = [OK, 400, 404, 422];

pub(crate) const UNPUBLISHED: &str = "unpublished";
pub(crate) const UNREACHABLE: &str = "unreachable";

/// An ending and the address of its registry.
pub(crate) type Servers = IndexMap<String, String>;

/// What a registry says. The note is empty, or the reason there is no date:
/// "unpublished" (the registry keeps it private), "unknown" (no such domain) or
/// "unreachable".
pub(crate) struct Answer {
    pub(crate) domain: Option<String>,
    pub(crate) expires: Option<i64>,
    pub(crate) note: &'static str,
}

impl Answer {
    const fn nothing(note: &'static str) -> Self {
        Self {
            domain: None,
            expires: None,
            note,
        }
    }
}

/// The registries of the endings.
pub(crate) struct Registry {
    /// Empty while it is not known.
    servers: Servers,
    was_asked: bool,
}

impl Registry {
    /// `use($servers)`: the list as it was kept, or nothing to ask for it.
    pub(crate) const fn new(servers: Servers) -> Self {
        Self {
            servers,
            was_asked: false,
        }
    }

    /// `servers()`.
    pub(crate) fn servers(&mut self) -> &Servers {
        if self.servers.is_empty() && !self.was_asked {
            self.was_asked = true;
            let list = env::var(OTHER_LIST).ok().filter(|list| !list.is_empty());
            let (_, body) = get(list.as_deref().unwrap_or(LIST));
            for service in body["services"].as_array().into_iter().flatten() {
                self.add(service);
            }
        }
        &self.servers
    }

    /// Adds the endings of a registry with its address, a secure one if there
    /// is one.
    fn add(&mut self, service: &Json) {
        let addresses = texts(&service[1]);
        let secure = addresses
            .iter()
            .find(|address| address.starts_with("https://"));
        let Some(address) = secure.or_else(|| addresses.first()) else {
            return;
        };
        let address = format!("{}/", address.trim_end_matches('/'));
        for ending in texts(&service[0]) {
            self.servers
                .insert(ending.to_ascii_lowercase(), address.clone());
        }
    }

    /// `read($name)`: `name` is the domain itself or any name under it.
    pub(crate) fn read(&mut self, name: &str) -> Answer {
        let servers = self.servers();
        if servers.is_empty() {
            return Answer::nothing(UNREACHABLE);
        }
        let labels: Vec<_> = name.split('.').collect();
        let Some(server) = labels.last().and_then(|ending| servers.get(*ending)) else {
            return Answer::nothing(UNPUBLISHED);
        };
        let mut found = Answer::nothing("unknown");
        // shop.example.co.uk: first co.uk, which is nobody's domain, then
        // example.co.uk. Some registries answer for co.uk too, without a date,
        // so an answer like that only counts when no longer name has one.
        for take in 2..=labels.len().min(4) {
            let domain = labels[labels.len() - take..].join(".");
            let (status, body) = get(&format!("{server}domain/{domain}"));
            if status == OK && body["objectClassName"] == "domain" {
                let expires = expiry(&body);
                found = Answer {
                    domain: Some(domain),
                    expires,
                    note: if expires.is_none() { UNPUBLISHED } else { "" },
                };
                if expires.is_some() {
                    return found;
                }
            } else if !NO_DOMAIN.contains(&status) {
                return Answer::nothing(UNREACHABLE);
            }
        }
        found
    }
}

fn texts(list: &Json) -> Vec<&str> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(Json::as_str).collect()
}

fn expiry(body: &Json) -> Option<i64> {
    let mut events = body["events"].as_array()?.iter();
    let date = events.find_map(|event| {
        let is_expiration = event["eventAction"] == "expiration";
        event["eventDate"].as_str().filter(|_| is_expiration)
    });
    let date = date.filter(|date| !date.is_empty())?;
    let date = DateTimeImmutable::new(date, None).ok()?;
    Some(date.get_timestamp())
}

/// The status and the body. The status is 0 when there was no answer.
fn get(url: &str) -> (i64, Json) {
    let answer = || -> Result<_> {
        let agent = format!(
            "{}/{} (customer domains plugin)",
            constants::SOFTWARE,
            constants::VERSION
        );
        let headers: PhpArray = php_array![
            "Accept" => "application/rdap+json, application/json",
            "User-Agent" => agent,
        ];
        let options = php_array![
            "timeout" => TIMEOUT,
            "max_duration" => TIMEOUT,
            "max_redirects" => 3,
            "headers" => headers,
        ];
        let response = http_client::create()?.request("GET", url.as_bytes(), options)?;
        Ok((response.get_status_code()?, response.get_content(false)?))
    };
    match answer() {
        Ok((status, body)) => (status, serde_json::from_slice(&body).unwrap_or_default()),
        Err(error) => {
            tracing::debug!("no answer of {url}: {error}");
            (0, Json::Null)
        }
    }
}
