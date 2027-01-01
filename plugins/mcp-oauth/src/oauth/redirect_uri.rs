//! `RedirectUriValidators/RedirectUriValidator.php`: an address of a client
//! must be one of its list. A program on the same computer can use each port.

/// The parts of an address on the same computer, without the port.
#[derive(Debug, PartialEq, Eq)]
struct Loopback<'a> {
    user: Option<&'a str>,
    host: &'a str,
    rest: &'a str,
}

impl<'a> Loopback<'a> {
    /// The address, if it is `http://127.0.0.1` or `http://[::1]`.
    fn parse(uri: &'a str) -> Option<Self> {
        const SCHEME: &str = "http://";
        let (scheme, uri) = uri.split_at_checked(SCHEME.len())?;
        if !scheme.eq_ignore_ascii_case(SCHEME) {
            return None;
        }
        let end = uri.find(['/', '?', '#']).unwrap_or(uri.len());
        let (authority, rest) = uri.split_at(end);
        let (user, place) = match authority.rsplit_once('@') {
            Some((user, place)) => (Some(user), place),
            None => (None, authority),
        };
        let hosts = ["127.0.0.1", "[::1]"];
        let host = hosts.into_iter().find(|host| {
            let port = place.strip_prefix(host);
            port.is_some_and(|port| {
                let digits = port.strip_prefix(':');
                port.is_empty()
                    || digits.is_some_and(|port| {
                        port.is_empty() || port.parse::<u16>().is_ok() && !port.starts_with('+')
                    })
            })
        })?;
        Some(Self { user, host, rest })
    }
}

/// `validateRedirectUri($redirectUri)`.
pub(super) fn is_allowed(uri: &str, allowed: &[String]) -> bool {
    match Loopback::parse(uri) {
        Some(uri) => allowed
            .iter()
            .any(|allowed| Loopback::parse(allowed).as_ref() == Some(&uri)),
        None => allowed.iter().any(|allowed| allowed == uri),
    }
}
