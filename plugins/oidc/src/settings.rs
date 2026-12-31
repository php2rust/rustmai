//! `Oidc/Settings.php`: the settings in the environment.

use std::env;

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_URL, filter_var};
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::url::{parse_url, urlencode};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};

use crate::failure::Failure;

const ENABLED: &str = "KIMAI_OIDC_ENABLED";
const CONFIGURATION: &str = "KIMAI_OIDC_CONFIG";
const SECRET: &str = "KIMAI_OIDC_CLIENT_SECRET";
const CALLBACK: &[u8] = b"/auth/oidc/callback";
const VARIANTS: [&str; 3] = ["outline-primary", "primary", "outline-secondary"];
const HTTPS_PORT: i64 = 443;
/// The levels of JSON that `json_decode()` reads.
pub(crate) const DEPTH: usize = 512;
/// The characters that `trim()` removes.
const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];

/// How this program tells the provider who it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClientAuth {
    Basic,
    Post,
    None,
}

/// The settings after all checks.
pub(crate) struct Settings {
    pub(crate) issuer: String,
    pub(crate) client_id: String,
    pub(crate) redirect_uri: String,
    pub(crate) scopes: Vec<String>,
    /// `trusted_additional_audiences`.
    pub(crate) audiences: Vec<String>,
    /// The ids of the users, by the issuer and the subject.
    pub(crate) links: PhpArray,
    pub(crate) links_by_email: bool,
    pub(crate) button_label: String,
    pub(crate) button_variant: String,
    pub(crate) claim_requirements: PhpArray,
    pub(crate) role_claim: String,
    /// The roles that a value of the provider permits.
    pub(crate) role_map: PhpArray,
    client_auth: ClientAuth,
    secret: String,
}

/// `$array[$name] ?? null`.
pub(crate) fn item(array: &PhpArray, name: &str) -> Value {
    array.get(&Key::from(name)).cloned().unwrap_or(Value::Null)
}

/// A text of JSON, which is always UTF-8.
pub(crate) fn string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// The texts of a list, or none when a value is something else.
pub(crate) fn strings(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Array(list) if list.is_list() => list.values().map(string).collect(),
        _ => None,
    }
}

/// `array_is_list($value) && $value !== []` with the names of roles.
fn are_roles(value: &Value) -> bool {
    let is_role = |role: &String| {
        role.strip_prefix("ROLE_").is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        })
    };
    strings(value).is_some_and(|roles| !roles.is_empty() && roles.iter().all(is_role))
}

/// `[\x21\x23-\x5B\x5D-\x7E]+`.
fn is_scope(scope: &str) -> bool {
    !scope.is_empty()
        && scope
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'"' && byte != b'\\')
}

fn are_arrays(values: &PhpArray) -> bool {
    values
        .values()
        .all(|value| matches!(value, Value::Array(_)))
}

/// `Settings::$enabled`: `%env(bool:KIMAI_OIDC_ENABLED)%`.
pub(crate) fn is_enabled() -> bool {
    let value = env::var(ENABLED).unwrap_or_default().to_ascii_lowercase();
    match value.as_str() {
        "true" | "on" | "yes" => true,
        number => number
            .trim()
            .parse::<f64>()
            .is_ok_and(|number| number != 0.0),
    }
}

/// `origin($url)`: the host and the port of an address with HTTPS.
pub(crate) fn origin(url: &str) -> Result<String, Failure> {
    const INVALID: Failure = Failure("Invalid OIDC HTTPS URL.");
    let is_url = filter_var(&url.into(), FILTER_VALIDATE_URL, &Value::Null);
    let is_url = is_url.is_ok_and(|url| url != Value::Bool(false));
    let has_blank = url
        .bytes()
        .any(|byte| matches!(byte, b'\\' | 0..=0x20 | 0x7f));
    let parts = parse_url(url.as_bytes()).filter(|_| is_url && !has_blank);
    let parts = parts.ok_or(INVALID)?;
    let has_more = parts.user.is_some()
        || parts.pass.is_some()
        || parts.fragment.is_some()
        || parts.query.is_some();
    if has_more || parts.scheme.as_deref() != Some(b"https") {
        return Err(INVALID);
    }
    let host = parts
        .host
        .filter(|host| !matches!(host.as_slice(), b"" | b"0"));
    let host = String::from_utf8_lossy(&host.ok_or(INVALID)?).to_ascii_lowercase();
    Ok(format!("{host}:{}", parts.port.unwrap_or(HTTPS_PORT)))
}

impl Settings {
    /// `get()`.
    pub(crate) fn read() -> Result<Self, Failure> {
        const INVALID: Failure = Failure("Invalid OIDC configuration.");
        const INVALID_ROLES: Failure = Failure("Invalid OIDC role mapping.");
        let text = env::var(CONFIGURATION).unwrap_or_else(|_| "{}".to_owned());
        let settings = decode_assoc(text.as_bytes(), DEPTH, false).map_err(|_| Failure::JSON)?;
        let settings = match settings {
            Value::Array(settings) => settings,
            _ => PhpArray::new(),
        };
        let required = |name| {
            let value = string(&item(&settings, name)).filter(|value| !value.is_empty());
            value.ok_or(Failure("Missing OIDC configuration."))
        };
        let issuer = required("issuer")?;
        let client_id = required("client_id")?;
        let redirect_uri = required("redirect_uri")?;
        origin(&issuer)?;
        origin(&redirect_uri)?;
        let path = parse_url(redirect_uri.as_bytes()).and_then(|url| url.path);
        if !path.unwrap_or_default().ends_with(CALLBACK) {
            return Err(Failure("Invalid OIDC callback path."));
        }

        let find = |name: &str| settings.get(&Key::from(name)).cloned();
        let array = |name: &str| match find(name) {
            None => Ok(PhpArray::new()),
            Some(Value::Array(array)) => Ok(array),
            Some(_) => Err(INVALID),
        };
        let text = |name: &str, default: &str| match find(name) {
            None => Ok(default.to_owned()),
            Some(value) => string(&value).ok_or(INVALID),
        };
        let scopes = array("scopes")?;
        let button_label = text("button_label", "Sign in with OpenID Connect")?;
        let button_variant = text("button_variant", "outline-primary")?;
        let client_auth = match text("client_auth", "client_secret_basic")?.as_str() {
            "client_secret_basic" => ClientAuth::Basic,
            "client_secret_post" => ClientAuth::Post,
            "none" => ClientAuth::None,
            _ => return Err(INVALID),
        };
        let secret = env::var(SECRET).unwrap_or_default();
        let links = array("links")?;
        let links_by_email = match find("link_by_verified_email") {
            None => false,
            Some(Value::Bool(is_on)) => is_on,
            Some(_) => return Err(INVALID),
        };
        let claim_requirements = array("claim_requirements")?;
        let role_map = array("role_map")?;
        let role_claim = text("role_claim", "groups")?;
        if !scopes.is_list()
            || button_label.trim_matches(BLANKS).is_empty()
            || !VARIANTS.contains(&button_variant.as_str())
            || (client_auth != ClientAuth::None && secret.is_empty())
        {
            return Err(INVALID);
        }
        let audiences = match find("trusted_additional_audiences") {
            None => Vec::new(),
            Some(Value::Array(list)) if list.is_list() => {
                let audiences = strings(&Value::Array(list));
                let audiences = audiences.filter(|audiences| {
                    let mut audiences = audiences.iter();
                    audiences.all(|audience| !audience.trim_matches(BLANKS).is_empty())
                });
                audiences.ok_or(Failure("Invalid OIDC additional audience."))?
            }
            Some(_) => return Err(Failure("Invalid OIDC additional audience list.")),
        };
        let scopes = strings(&Value::Array(scopes));
        let scopes = scopes.filter(|scopes| scopes.iter().all(|scope| is_scope(scope)));
        let scopes = scopes.ok_or(Failure("Invalid OIDC scope."))?;
        if !are_arrays(&links) {
            return Err(Failure("Invalid OIDC account links."));
        }
        if !role_map.values().all(are_roles) {
            return Err(INVALID_ROLES);
        }
        Ok(Self {
            issuer,
            client_id,
            redirect_uri,
            scopes,
            audiences,
            links,
            links_by_email,
            button_label,
            button_variant,
            claim_requirements,
            role_claim,
            role_map,
            client_auth,
            secret,
        })
    }

    /// `tokenOptions($body)`: a request with the name and the secret of this
    /// program.
    pub(crate) fn token_options(&self, mut body: PhpArray) -> PhpArray {
        let encoded = |text: &str| Value::string(urlencode(text.as_bytes()));
        if self.client_auth == ClientAuth::Basic {
            let account = php_array![encoded(&self.client_id), encoded(&self.secret)];
            return php_array!["auth_basic" => account, "body" => body];
        }
        body.insert(Key::from("client_id"), self.client_id.as_str().into());
        if self.client_auth == ClientAuth::Post {
            body.insert(Key::from("client_secret"), self.secret.as_str().into());
        }
        php_array!["body" => body]
    }
}
