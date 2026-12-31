//! `Push/Servers.php`: the push servers that an app can use.
//!
//! `UNIFIEDPUSH_SERVERS` has their addresses with commas between them. `*`
//! permits each server with `https`, and this is also the default.
//! `PUBLIC=INTERNAL` sends the messages for `PUBLIC` to `INTERNAL`.

use std::env;

use php2rs_compatibility_tools::value::url::parse_url;

const MAX_LENGTH: usize = 1000;

/// The addresses of a server, without a slash at their end.
struct Server {
    public: String,
    /// Where the program sends the messages.
    delivery: String,
}

pub(crate) struct Servers {
    all: Vec<Server>,
    permits_any: bool,
}

impl Servers {
    pub(crate) fn from_environment() -> Self {
        Self::parse(&env::var("UNIFIEDPUSH_SERVERS").unwrap_or_default())
    }

    fn parse(value: &str) -> Self {
        let mut servers = Self {
            all: Vec::new(),
            permits_any: false,
        };
        let clean = |address: &str| address.trim().trim_end_matches('/').to_owned();
        for entry in value.split(',') {
            let (public, delivery) = match entry.split_once('=') {
                Some((public, delivery)) => (clean(public), clean(delivery)),
                None => (clean(entry), clean(entry)),
            };
            if public == "*" {
                servers.permits_any = true;
            } else if !public.is_empty() {
                servers.all.retain(|server| server.public != public);
                servers.all.push(Server { public, delivery });
            }
        }
        servers.permits_any |= servers.all.is_empty();
        servers
    }

    /// `match($endpoint)`: the server, and the address of the endpoint on it.
    fn find<'a>(&self, endpoint: &'a str) -> Option<(&Server, &'a str)> {
        self.all.iter().find_map(|server| {
            let path = endpoint.strip_prefix(&server.public)?;
            path.starts_with('/').then_some((server, path))
        })
    }

    /// `isAllowed($endpoint)`.
    pub(crate) fn is_allowed(&self, endpoint: &str) -> bool {
        let is_space = |character: char| character.is_ascii_whitespace() || character == '\u{b}';
        if endpoint.len() > MAX_LENGTH || endpoint.contains(is_space) {
            return false;
        }
        let Some(url) = parse_url(endpoint.as_bytes()) else {
            return false;
        };
        if url.host.is_none_or(|host| host.is_empty()) {
            return false;
        }
        let is_secure = match url.scheme.as_deref() {
            Some(b"https") => true,
            Some(b"http") => false,
            _ => return false,
        };
        self.find(endpoint).is_some() || (self.permits_any && is_secure)
    }

    /// `deliveryUrl($endpoint)`.
    pub(crate) fn delivery_url(&self, endpoint: &str) -> String {
        self.find(endpoint).map_or_else(
            || endpoint.to_owned(),
            |(server, path)| format!("{}{path}", server.delivery),
        )
    }
}
