//! `Service/AsyntaiSettings.php`: the settings, which are stored with those of
//! the application.

use std::env;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::error::throwable;
use kimai_rs::repository::configuration::save;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_http_kernel::exception::Throwable;

const DEFAULT_ORIGIN: &str = "https://asyntai.com";
const DOMAIN: &str = "asyntai.com";
const SITE_ID_LENGTH: usize = 64;

const SITE_ID: &str = "asyntai.site_id";
const SCRIPT_URL: &str = "asyntai.script_url";
const ACCOUNT_EMAIL: &str = "asyntai.account_email";
const SHOW_USERS: &str = "asyntai.show_users";
const SHOW_LOGIN: &str = "asyntai.show_login";

/// `getOrigin()`: the server, which `ASYNTAI_ORIGIN` can change for a test.
pub(crate) fn origin() -> String {
    let origin = env::var("ASYNTAI_ORIGIN").unwrap_or_default();
    let origin = Some(origin).filter(|origin| !origin.is_empty());
    let origin = origin.as_deref().unwrap_or(DEFAULT_ORIGIN);
    origin.trim_end_matches('/').to_owned()
}

/// `isValidSiteId($siteId)`.
pub(crate) fn is_valid_site_id(id: &str) -> bool {
    let is_valid = |byte: u8| byte.is_ascii_alphanumeric() || b"_-".contains(&byte);
    (1..=SITE_ID_LENGTH).contains(&id.len()) && id.bytes().all(is_valid)
}

/// If the address is one of `asyntai.com` or of a subdomain.
fn is_official(url: &str) -> bool {
    const SCHEME: &str = "https://";
    let has_scheme = url
        .get(..SCHEME.len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(SCHEME));
    let address = url.get(SCHEME.len()..).unwrap_or_default();
    let Some((host, path)) = address.split_once('/').filter(|_| has_scheme) else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let Some(subdomains) = host.strip_suffix(DOMAIN) else {
        return false;
    };
    let is_name = |name: &str| {
        let is_valid = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        !name.is_empty() && name.bytes().all(is_valid)
    };
    let mut names = subdomains.strip_suffix('.').into_iter();
    let are_names = subdomains.is_empty() || names.any(|names| names.split('.').all(is_name));
    let is_forbidden = |character: char| {
        character.is_ascii_whitespace() || character == '\u{b}' || "\"'<>".contains(character)
    };
    are_names && !path.contains(is_forbidden)
}

/// `cleanScriptUrl($url)`: another address cannot give the script.
pub(crate) fn clean_script_url(url: &str) -> String {
    let (url, origin) = (trim(url), origin());
    if is_official(url) || url.starts_with(&format!("{origin}/")) {
        url.to_owned()
    } else {
        format!("{origin}/static/js/chat-widget.js")
    }
}

/// `trim($text)`.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}'])
}

/// The stored settings.
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    fn read(&self, name: &str) -> Option<String> {
        let value = self.0.find(name);
        let value = (!value.is_null()).then(|| value.to_php_string());
        value
            .flatten()
            .map(|value| value.to_string_lossy().into_owned())
    }

    /// Nothing without a connection.
    pub(crate) fn site_id(&self) -> Option<String> {
        self.read(SITE_ID).filter(|id| is_valid_site_id(id))
    }

    pub(crate) fn account_email(&self) -> String {
        self.read(ACCOUNT_EMAIL).unwrap_or_default()
    }

    pub(crate) fn script_url(&self) -> String {
        clean_script_url(&self.read(SCRIPT_URL).unwrap_or_default())
    }

    /// `showToUsers()`.
    pub(crate) fn shows_to_users(&self) -> bool {
        self.read(SHOW_USERS).is_none_or(|value| value == "1")
    }

    /// `showOnLogin()`.
    pub(crate) fn shows_on_login(&self) -> bool {
        self.read(SHOW_LOGIN).is_none_or(|value| value == "1")
    }
}

fn write(services: &Services, settings: &[(&str, Value)]) -> Result<(), Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    save(manager, settings).map_err(throwable)
}

/// `saveConnection($siteId, $scriptUrl, $accountEmail)`.
pub(crate) fn save_connection(
    services: &Services,
    site_id: &str,
    script_url: &str,
    account_email: &str,
) -> Result<(), Throwable> {
    let settings = [
        (SITE_ID, site_id.into()),
        (SCRIPT_URL, script_url.into()),
        (ACCOUNT_EMAIL, account_email.into()),
    ];
    write(services, &settings)
}

/// `saveDisplay($showUsers, $showLogin)`.
pub(crate) fn save_display(
    services: &Services,
    shows_to_users: bool,
    shows_on_login: bool,
) -> Result<(), Throwable> {
    let settings = [(SHOW_USERS, shows_to_users), (SHOW_LOGIN, shows_on_login)];
    write(
        services,
        &settings.map(|(name, value)| (name, value.into())),
    )
}
