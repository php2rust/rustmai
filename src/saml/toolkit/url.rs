//! `src/Saml2/Utils.php` of php-saml: the address of the request.

use php2rs_compatibility_tools::value::url::urlencode;

use super::settings::is_url;
use super::{SamlError, is_empty};

/// The variables of `$_SERVER` that tell the address.
#[derive(Clone, Debug, Default)]
pub struct Server {
    /// `HTTP_HOST`.
    pub host: Option<String>,
    /// `SERVER_NAME`.
    pub name: Option<String>,
    /// `SERVER_PORT`.
    pub port: Option<String>,
    /// `HTTPS`.
    pub https: Option<String>,
    /// `REQUEST_URI`.
    pub request_uri: String,
    /// `QUERY_STRING`.
    pub query: String,
    /// `SCRIPT_NAME` with `PATH_INFO`.
    pub script: String,
    /// The values of a proxy that the installation trusts.
    pub proxy: Option<Proxy>,
}

/// The headers of a proxy.
#[derive(Clone, Debug, Default)]
pub struct Proxy {
    /// `X-Forwarded-Host`.
    pub host: Option<String>,
    /// `X-Forwarded-Port`.
    pub port: Option<String>,
    /// `X-Forwarded-Proto`.
    pub protocol: Option<String>,
}

/// The parts of the setting `baseurl`.
#[derive(Clone, Debug)]
struct Base {
    host: String,
    port: i64,
    protocol: &'static str,
    path: String,
}

/// The address of the request.
#[derive(Clone, Debug)]
pub struct Address {
    server: Server,
    base: Option<Base>,
}

impl Address {
    /// The address, with the setting `baseurl` in the place of what the
    /// request says.
    pub fn new(server: Server, base_url: &str) -> Self {
        let base = (!is_empty(base_url)).then(|| base(base_url)).flatten();
        Self { server, base }
    }

    /// `getRawHost()`.
    fn raw_host(&self) -> String {
        if let Some(base) = self.base.as_ref().filter(|base| !is_empty(&base.host)) {
            return base.host.clone();
        }
        let proxy = self.server.proxy.as_ref();
        if let Some(host) = proxy.and_then(|proxy| proxy.host.as_deref()) {
            return first(host).trim().to_owned();
        }
        let host = self
            .server
            .host
            .clone()
            .or_else(|| self.server.name.clone());
        host.unwrap_or_default()
    }

    /// `getSelfPort()`.
    fn port(&self) -> Option<i64> {
        if let Some(base) = &self.base {
            return Some(base.port);
        }
        let proxy = self.server.proxy.as_ref();
        if let Some(port) = proxy.and_then(|proxy| proxy.port.as_deref()) {
            return normalize_port(first(port));
        }
        if let Some(port) = &self.server.port {
            return normalize_port(port);
        }
        let host = self.raw_host();
        let (_, port) = host.split_once(':')?;
        normalize_port(port)
    }

    /// `getSelfProtocol()`.
    fn protocol(&self) -> String {
        if let Some(base) = &self.base {
            return base.protocol.to_owned();
        }
        if self.port() == Some(443) {
            return "https".to_owned();
        }
        let proxy = self.server.proxy.as_ref();
        if let Some(protocol) = proxy.and_then(|proxy| proxy.protocol.as_deref()) {
            return first(protocol).trim().to_owned();
        }
        match self.server.https.as_deref() {
            Some(https) if !is_empty(https) && https != "off" => "https".to_owned(),
            _ => "http".to_owned(),
        }
    }

    /// `getSelfURLhost()`.
    pub fn host(&self) -> String {
        let protocol = match self.protocol().as_str() {
            "https" => "https",
            _ => "http",
        };
        let host = self.raw_host();
        let host = host.split(':').next().unwrap_or_default();
        match self.port() {
            None | Some(80 | 443) => format!("{protocol}://{host}"),
            Some(port) => format!("{protocol}://{host}:{port}"),
        }
    }

    /// `getSelfRoutedURLNoQuery()`: the address without the query.
    pub fn routed(&self) -> String {
        let mut route = self.server.request_uri.clone();
        let query = &self.server.query;
        if !is_empty(query) {
            // `strLreplace($query, '', $route)`.
            if let Some(start) = route.rfind(query.as_str()) {
                route.replace_range(start..start + query.len(), "");
            }
            if route.ends_with('?') {
                route.pop();
            }
        }
        let url = self.host() + &self.with_base_path(&route);
        match url.split_once('?') {
            Some((url, _)) => url.to_owned(),
            None => url,
        }
    }

    /// `getSelfURLNoQuery()`: the address of the script.
    pub fn script(&self) -> String {
        self.host() + &self.with_base_path(&self.server.script)
    }

    /// `buildWithBaseURLPath($info)`, or the path itself if there is no base.
    fn with_base_path(&self, path: &str) -> String {
        let Some(base) = &self.base else {
            return path.to_owned();
        };
        let rest = if base.path == "/" {
            path.to_owned()
        } else {
            path.replace(&base.path, "")
        };
        format!("{}{}", base.path, rest.trim_matches('/'))
    }
}

/// `setBaseURL($baseurl)`: `None` for a text that is not a URL.
fn base(url: &str) -> Option<Base> {
    let (scheme, rest) = url.split_once("://")?;
    if !["http", "https"].contains(&scheme.to_ascii_lowercase().as_str()) {
        return None;
    }
    let (protocol, port) = if url.contains("https://") {
        ("https", 443)
    } else {
        ("http", 80)
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = match host.split_once(':') {
        Some((host, own)) => (host, normalize_port(own).unwrap_or(port)),
        None => (host, port),
    };
    let path = match path.trim_matches('/') {
        "" | "0" => "/".to_owned(),
        path => format!("/{path}/"),
    };
    Some(Base {
        host: host.to_owned(),
        port,
        protocol,
        path,
    })
}

/// `normalizePort($port)`.
fn normalize_port(port: &str) -> Option<i64> {
    let port = port.trim();
    let is_number = !port.starts_with('0') && port.bytes().all(|byte| byte.is_ascii_digit());
    let port = port.parse().ok().filter(|_| is_number)?;
    (1..=65_535).contains(&port).then_some(port)
}

/// The first value of the header of a chain of proxies.
fn first(header: &str) -> &str {
    header.split(',').next().unwrap_or_default()
}

/// `redirect($url, $parameters, true)`: the address with these parameters.
///
/// # Errors
///
/// The address is not one of HTTP.
pub fn redirect(
    address: &Address,
    url: &str,
    parameters: &[(&str, &str)],
) -> Result<String, SamlError> {
    let url = if url.starts_with('/') {
        address.host() + url
    } else {
        url.to_owned()
    };
    let is_http = url.split_once("://").is_some_and(|(scheme, _)| {
        ["http", "https"].contains(&scheme.to_ascii_lowercase().as_str())
    });
    let is_valid = is_url(&url);
    if !is_http || !is_valid {
        let url = if is_valid { url.as_str() } else { "" };
        return Err(SamlError::new(format!("Redirect to invalid URL: {url}")));
    }
    let encode = |text: &str| String::from_utf8_lossy(&urlencode(text.as_bytes())).into_owned();
    let parameters: Vec<_> = parameters
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect();
    let separator = if url.contains('?') { '&' } else { '?' };
    Ok(format!("{url}{separator}{}", parameters.join("&")))
}
