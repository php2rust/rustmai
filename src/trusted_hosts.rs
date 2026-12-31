//! `src/Configuration/TrustedHostsEnvVarProcessor.php`: the names of the
//! server as one pattern, and what the requests trust.

use std::cell::Cell;

use php2rs_compatibility_tools::regex::preg_quote;
use symfony_http_foundation::exception::Error;
use symfony_http_foundation::request::Request;

use crate::config::Config;

/// The headers of a proxy that count, as in the default settings of the
/// framework.
const PROXY_HEADERS: i64 = Request::HEADER_X_FORWARDED_FOR
    | Request::HEADER_X_FORWARDED_PORT
    | Request::HEADER_X_FORWARDED_PROTO;

/// The proxy that stands for the address of the present request, whatever it is.
const REMOTE_ADDRESS: &str = "REMOTE_ADDR";

thread_local! {
    /// This thread has the settings.
    static HAS_SETTINGS: Cell<bool> = const { Cell::new(false) };
}

/// Tells `Request` which hosts and proxies it can trust. The port keeps these
/// static values for each thread, so each thread that answers requests calls
/// this function.
///
/// # Errors
///
/// The pattern of the hosts is not a regular expression.
pub fn trust(config: &Config) -> Result<(), Error> {
    let has_remote_address = config
        .trusted_proxies
        .iter()
        .any(|name| name == REMOTE_ADDRESS);
    if HAS_SETTINGS.get() && !has_remote_address {
        return Ok(());
    }
    if !config.trusted_hosts.is_empty() {
        Request::set_trusted_hosts([config.trusted_hosts.as_str()])?;
    }
    if !config.trusted_proxies.is_empty() {
        let proxies = config.trusted_proxies.iter().map(String::as_str);
        Request::set_trusted_proxies(proxies, PROXY_HEADERS)?;
    }
    HAS_SETTINGS.set(true);
    Ok(())
}

/// A host name or an IPv6 address in brackets.
fn is_host(name: &str) -> bool {
    let is_name = |character: char| character.is_ascii_alphanumeric() || "_.-".contains(character);
    let is_address = |character: char| character.is_ascii_hexdigit() || ":.".contains(character);
    let address = name
        .strip_prefix('[')
        .and_then(|name| name.strip_suffix(']'));
    match address {
        Some(address) => !address.is_empty() && address.chars().all(is_address),
        None => !name.is_empty() && name.chars().all(is_name),
    }
}

/// The host of an entry, and if the entry starts with an anchor.
fn entry(text: &str) -> Option<(&str, bool)> {
    let start = ["^", r"\A"]
        .iter()
        .find_map(|anchor| text.strip_prefix(anchor));
    let host = start.unwrap_or(text);
    let end = ["$", r"\z", r"\Z"]
        .iter()
        .find_map(|anchor| host.strip_suffix(anchor));
    let host = end.unwrap_or(host);
    is_host(host).then_some((host, start.is_some()))
}

/// The pattern for the value of `TRUSTED_HOSTS`. Names that `|` separates
/// become an anchored pattern, and a name without an anchor also stands for
/// its subdomains. Each other value is a regular expression that stays as it
/// is.
pub fn pattern(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    let (mut hosts, mut subdomains) = (Vec::new(), Vec::new());
    for name in value.split('|') {
        let Some((host, is_exact)) = entry(name.trim()) else {
            return value.to_owned();
        };
        let host = preg_quote(host.as_bytes(), None);
        let host = String::from_utf8_lossy(&host).into_owned();
        if is_exact {
            hosts.push(host);
        } else {
            subdomains.push(host);
        }
    }
    let has_exact = !hosts.is_empty();
    if !subdomains.is_empty() {
        hosts.push(format!(r"(?:.+\.)?(?:{})", subdomains.join("|")));
    }
    // A name can have a dot at its end.
    match &hosts[..] {
        [host] if !has_exact => format!(r"^{host}\.?$"),
        _ => format!(r"^(?:{})\.?$", hosts.join("|")),
    }
}
