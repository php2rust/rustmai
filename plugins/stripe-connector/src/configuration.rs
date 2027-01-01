//! `Common/Configuration`: the settings, which are variables of the
//! environment with the names of the PHP plugin.

use std::collections::HashMap;
use std::path::Path;
use std::{env, fs};

const PREFIX: &str = "KIMAI_STRIPE_CONNECTOR_";
const NAMES: [&str; 7] = [
    ENABLED,
    INSTANCE_ID,
    PAYMENT_LINKS_ENABLED,
    RECONCILIATION_ENABLED,
    CLEANUP_GRACE_DAYS,
    KEY,
    KEY_FILE,
];
const ENABLED: &str = "ENABLED";
const INSTANCE_ID: &str = "INSTANCE_ID";
const PAYMENT_LINKS_ENABLED: &str = "PAYMENT_LINKS_ENABLED";
const RECONCILIATION_ENABLED: &str = "RECONCILIATION_ENABLED";
const CLEANUP_GRACE_DAYS: &str = "CLEANUP_GRACE_DAYS";
const KEY: &str = "STRIPE_API_KEY";
const KEY_FILE: &str = "STRIPE_API_KEY_FILE";

const DEFAULT_GRACE_DAYS: i64 = 7;
const MIN_GRACE_DAYS: i64 = 1;
const MAX_GRACE_DAYS: i64 = 3650;

/// What `trim()` removes.
pub(crate) const SPACES: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\x0B'];

/// `KimaiInstanceId`: the UUID of this installation, in small letters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstanceId(pub(crate) String);

impl InstanceId {
    /// A UUID of the versions 1 to 8.
    pub(crate) fn new(value: &str) -> Option<Self> {
        const LENGTHS: [usize; 5] = [8, 4, 4, 4, 12];
        let value = value.to_ascii_lowercase();
        let parts: Vec<_> = value.split('-').collect();
        let is_uuid = parts.iter().map(|part| part.len()).eq(LENGTHS)
            && parts
                .concat()
                .bytes()
                .all(|digit| digit.is_ascii_hexdigit())
            && matches!(parts[2].as_bytes()[0], b'1'..=b'8')
            && matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b');
        is_uuid.then_some(Self(value))
    }
}

/// What the two functions of the plugin need.
#[derive(Debug, Clone)]
pub(crate) struct Access {
    pub(crate) instance: InstanceId,
    /// The key for the API of Stripe.
    pub(crate) key: String,
}

/// `ConnectorConfiguration`.
#[derive(Debug, Clone)]
pub(crate) struct Configuration {
    /// For the links in new invoices, if they are on.
    pub(crate) payment_links: Option<Access>,
    /// For the two commands, if they are on.
    pub(crate) reconciliation: Option<Access>,
    /// How old a link without an invoice must be, in days.
    pub(crate) grace_days: i64,
}

/// The variables of the plugin.
struct Variables(HashMap<&'static str, String>);

impl Variables {
    fn read() -> Self {
        let value = |name| {
            let value = env::var_os(format!("{PREFIX}{name}"))?;
            Some((name, value.to_string_lossy().into_owned()))
        };
        Self(NAMES.into_iter().filter_map(value).collect())
    }

    /// `boolean($environment, $name, false)`.
    fn is_on(&self, name: &str) -> Result<bool, String> {
        let Some(value) = self.0.get(name) else {
            return Ok(false);
        };
        match value.to_ascii_lowercase().as_str() {
            "1" | "true" => Ok(true),
            "0" | "false" => Ok(false),
            _ => Err(format!("{PREFIX}{name} must be true, false, 1, or 0.")),
        }
    }

    /// `positiveInteger(...)` for the days.
    fn grace_days(&self) -> Result<i64, String> {
        let name = format!("{PREFIX}{CLEANUP_GRACE_DAYS}");
        let Some(value) = self.0.get(CLEANUP_GRACE_DAYS) else {
            return Ok(DEFAULT_GRACE_DAYS);
        };
        let is_number = value.bytes().all(|digit| digit.is_ascii_digit());
        if value.is_empty() || value.starts_with('0') || !is_number {
            return Err(format!("{name} must be a positive integer."));
        }
        let days = value.parse().unwrap_or(i64::MAX);
        if (MIN_GRACE_DAYS..=MAX_GRACE_DAYS).contains(&days) {
            return Ok(days);
        }
        Err(format!(
            "{name} must be between {MIN_GRACE_DAYS} and {MAX_GRACE_DAYS}."
        ))
    }

    /// `stripeCredential($environment)`.
    fn key(&self) -> Result<Option<String>, String> {
        let key = match (self.0.get(KEY), self.0.get(KEY_FILE)) {
            (Some(_), Some(_)) => {
                let text =
                    "Direct and file-backed Stripe credential forms cannot both be configured.";
                return Err(text.to_owned());
            }
            (Some(key), None) => key.clone(),
            (None, Some(file)) => key_in(file)?,
            (None, None) => return Ok(None),
        };
        let secret = key.strip_prefix("rk_test_");
        let secret = secret.or_else(|| key.strip_prefix("rk_live_"));
        if secret.is_none_or(|secret| secret.is_empty() || secret.contains(char::is_whitespace)) {
            let text = "Stripe credential must be a restricted API key with an rk_test_ or rk_live_ prefix.";
            return Err(text.to_owned());
        }
        Ok(Some(key))
    }
}

/// The key in a file.
fn key_in(file: &str) -> Result<String, String> {
    if file.is_empty() {
        return Err("Configured Stripe secret file path must not be blank.".to_owned());
    }
    if !Path::new(file).is_file() {
        return Err("Configured Stripe secret file does not exist.".to_owned());
    }
    let content = fs::read(file);
    let content = content.map_err(|_| "Configured Stripe secret file is not readable.")?;
    let content = String::from_utf8_lossy(&content);
    let key = content.trim_matches(SPACES);
    if key.is_empty() {
        return Err("Configured Stripe secret file is blank after trimming.".to_owned());
    }
    Ok(key.to_owned())
}

impl Configuration {
    /// `loadFromEnvironment()`. The error is a text for the person who starts a
    /// command.
    pub(crate) fn load() -> Result<Self, String> {
        let variables = Variables::read();
        let is_enabled = variables.is_on(ENABLED)?;
        let has_links = variables.is_on(PAYMENT_LINKS_ENABLED)?;
        let has_reconciliation = variables.is_on(RECONCILIATION_ENABLED)?;
        let grace_days = variables.grace_days()?;
        let instance = variables.0.get(INSTANCE_ID).map(|id| {
            let id = InstanceId::new(id);
            id.ok_or("Kimai instance ID must be a non-nil canonical UUID.")
        });
        let instance = instance.transpose()?;
        let key = variables.key()?;
        if !is_enabled || !(has_links || has_reconciliation) {
            return Ok(Self {
                payment_links: None,
                reconciliation: None,
                grace_days,
            });
        }
        let access = Access {
            instance: instance
                .ok_or("An instance UUID is required when a Stripe capability is active.")?,
            key: key.ok_or(
                "A Stripe restricted API credential is required when a Stripe capability is active.",
            )?,
        };
        Ok(Self {
            payment_links: has_links.then(|| access.clone()),
            reconciliation: has_reconciliation.then_some(access),
            grace_days,
        })
    }
}
