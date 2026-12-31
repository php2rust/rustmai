//! `Sync/Settings.php`: the settings of the process.

use std::env;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_float;

/// In seconds.
const DEFAULT_TIMEOUT: f64 = 5.0;

/// The values of the variables `CALDAV_SYNC_...`.
pub(crate) struct Settings {
    /// The address of the calendar, with a slash at its end.
    pub(crate) url: String,
    pub(crate) username: String,
    pub(crate) password: String,
    pub(crate) calendar_name: String,
    pub(crate) calendar_color: String,
    users: Vec<String>,
    pub(crate) kimai_url: String,
    pub(crate) timeout: f64,
    pub(crate) ntfy_url: String,
    pub(crate) ntfy_topic: String,
    pub(crate) ntfy_token: String,
    pub(crate) ntfy_icon: String,
}

/// `env($name)`: an empty text when the variable is absent.
fn variable(name: &str) -> String {
    let value = env::var(format!("CALDAV_SYNC_{name}"));
    value.unwrap_or_default().trim().to_owned()
}

fn variable_or(name: &str, default: &str) -> String {
    Some(variable(name))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn address(name: &str) -> String {
    variable(name).trim_end_matches('/').to_owned()
}

impl Settings {
    /// The settings, or none without the address of a calendar.
    pub(crate) fn from_environment() -> Option<Self> {
        if variable("URL").is_empty() {
            return None;
        }
        let users = variable("USERS");
        let users = users.split(',').map(str::trim);
        let users = users.filter(|user| !user.is_empty());
        let timeout = to_float(&Value::from(variable("TIMEOUT")));
        Some(Self {
            url: format!("{}/", address("URL")),
            username: variable("USERNAME"),
            password: variable("PASSWORD"),
            calendar_name: variable_or("CALENDAR_NAME", "Kimai"),
            calendar_color: variable("CALENDAR_COLOR"),
            users: users.map(str::to_owned).collect(),
            kimai_url: address("KIMAI_URL"),
            timeout: if timeout > 0.0 {
                timeout
            } else {
                DEFAULT_TIMEOUT
            },
            ntfy_url: address("NTFY_URL"),
            ntfy_topic: variable_or("NTFY_TOPIC", "kimai-alerts"),
            ntfy_token: variable("NTFY_TOKEN"),
            ntfy_icon: variable("NTFY_ICON"),
        })
    }

    /// `includesUser($username)`: the calendar has the records of this user.
    pub(crate) fn has_user(&self, name: &str) -> bool {
        self.users.is_empty() || self.users.iter().any(|user| user == name)
    }
}
