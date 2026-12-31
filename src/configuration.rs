//! Ports `src/Configuration/SystemConfiguration.php`: the settings of the
//! installation, and over them the rows of `kimai2_configuration`.

use std::collections::HashSet;
use std::sync::{Arc, PoisonError, RwLock};

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::doctrine::entity::text;
use crate::{color, settings};

/// Stores a value at a path, and makes the arrays on the way.
fn insert_nested(array: &mut PhpArray, path: &[&[u8]], value: &Value) {
    let [name, rest @ ..] = path else {
        return;
    };
    let key = Key::from_bytes(name);
    if rest.is_empty() {
        array.insert(key, value.clone());
        return;
    }
    if !matches!(array.get(&key), Some(Value::Array(_))) {
        array.insert(key.clone(), Value::Array(PhpArray::new()));
    }
    if let Some(Value::Array(inner)) = array.get_mut(&key) {
        insert_nested(inner, rest, value);
    }
}

/// `SystemConfiguration`.
#[derive(Debug, Clone)]
pub struct SystemConfiguration {
    settings: PhpArray,
    /// The values of [`Self::replace`], which all copies share.
    replaced: Arc<RwLock<PhpArray>>,
}

impl SystemConfiguration {
    /// The settings of the installation, changed by the stored ones (name and
    /// value).
    ///
    /// # Errors
    ///
    /// The settings of the installation are not valid.
    pub fn new(stored: &PhpArray) -> Result<Self, String> {
        let mut configuration = Self {
            settings: settings::current()?.values.clone(),
            replaced: Arc::default(),
        };
        for (name, value) in stored.iter() {
            let name = String::from_utf8_lossy(&name.bytes()).into_owned();
            configuration.set(&name, value.clone());
        }
        Ok(configuration)
    }

    /// `set($key, $value)`: the value gets the type of the setting that it
    /// replaces, if that is a boolean or an integer.
    pub fn set(&mut self, name: &str, value: Value) {
        let (key, value) = self.typed(name, value);
        self.settings.insert(key, value);
    }

    /// `set($key, $value)` for the rest of the request: also the services that
    /// have a copy of the configuration get the value. A plugin can so give a
    /// setting that is only for the user.
    pub fn replace(&self, name: &str, value: Value) {
        let (key, value) = self.typed(name, value);
        let mut replaced = self
            .replaced
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        replaced.insert(key, value);
    }

    fn typed(&self, name: &str, value: Value) -> (Key, Value) {
        let key = Key::from_bytes(name.as_bytes());
        let value = match self.settings.get(&key) {
            Some(Value::Bool(_)) => Value::Bool(value.is_truthy()),
            Some(Value::Int(_)) => Value::Int(to_int(&value)),
            _ => value,
        };
        (key, value)
    }

    /// `find($key)`.
    pub fn find(&self, name: &str) -> Value {
        let key = Key::from_bytes(name.as_bytes());
        let replaced = self.replaced.read().unwrap_or_else(PoisonError::into_inner);
        let value = replaced.get(&key).or_else(|| self.settings.get(&key));
        value.cloned().unwrap_or(Value::Null)
    }

    /// `findArray($key)`: the settings below a name, as nested arrays.
    pub fn find_array(&self, name: &str) -> PhpArray {
        let prefix = format!("{name}.");
        let mut found = PhpArray::new();
        let replaced = self.replaced.read().unwrap_or_else(PoisonError::into_inner);
        for (key, value) in self.settings.iter().chain(replaced.iter()) {
            let key = key.bytes();
            if let Some(path) = key.strip_prefix(prefix.as_bytes()) {
                let path: Vec<_> = path.split(|byte| *byte == b'.').collect();
                insert_nested(&mut found, &path, value);
            }
        }
        found
    }

    fn is_on(&self, name: &str) -> bool {
        self.find(name).is_truthy()
    }

    /// `isSamlActive()`.
    pub fn is_saml_active(&self) -> bool {
        self.is_on("saml.activate")
    }

    /// `isExternalLoginActive()`.
    pub fn is_external_login_active(&self) -> bool {
        self.is_ldap_active() || self.is_saml_active()
    }

    /// `isLdapActive()`.
    pub fn is_ldap_active(&self) -> bool {
        self.is_on("ldap.activate")
    }

    /// `isUserAuthChangeAllowed()`: a super administrator can give an account
    /// of LDAP or SAML a password of this program.
    pub fn is_auth_change_allowed(&self) -> bool {
        self.is_external_login_active() && self.is_on("user.auth_change")
    }

    /// `isLoginFormActive()`: the form can be off only if SAML is active and
    /// LDAP is not.
    pub fn is_login_form_active(&self) -> bool {
        self.is_ldap_active() || !self.is_saml_active() || self.is_on("user.login")
    }

    /// `isPasswordResetActive()`.
    pub fn is_password_reset_active(&self) -> bool {
        self.is_login_form_active() && self.is_on("user.password_reset")
    }

    /// `isSelfRegistrationActive()`.
    pub fn is_self_registration_active(&self) -> bool {
        self.is_login_form_active() && self.is_on("user.registration")
    }

    /// `getPasswordResetTokenLifetime()`: the seconds in which a login link of
    /// a mail is valid.
    pub fn password_reset_token_lifetime(&self) -> i64 {
        to_int(&self.find("user.password_reset_token_ttl"))
    }

    /// `getPasswordResetRetryLifetime()`: the seconds before a user can ask
    /// for a new password again.
    pub fn password_reset_retry_lifetime(&self) -> i64 {
        to_int(&self.find("user.password_reset_retry_ttl"))
    }

    /// `getTimesheetIncrementMinutes()`: the minutes between two times that a
    /// field offers.
    pub fn time_increment_minutes(&self) -> i64 {
        self.increment("timesheet.time_increment")
    }

    /// `getTimesheetIncrementDuration()`: the minutes between two durations
    /// that a field offers.
    pub fn duration_increment_minutes(&self) -> i64 {
        self.increment("timesheet.duration_increment")
    }

    /// `getIncrement()`: without an own value, the rounding of the duration.
    fn increment(&self, name: &str) -> i64 {
        let step = self.find(name);
        let is_empty = step
            .to_php_string()
            .is_none_or(|step| step.trim_ascii().is_empty());
        if step.is_null() || is_empty {
            return to_int(&self.find("timesheet.rounding.default.duration"));
        }
        to_int(&step).max(0)
    }

    /// `isBreakTimeEnabled()`.
    pub fn is_break_time_enabled(&self) -> bool {
        self.is_on("timesheet.rules.break_time_active")
    }

    /// `getThemeColors()`: the names of the colors and their values. Each
    /// value is there one time.
    pub fn theme_colors(&self) -> Vec<(String, String)> {
        let setting = self.find("theme.color_choices").to_php_string();
        let setting = setting.unwrap_or_default();
        let setting = setting.to_string_lossy();
        if setting.is_empty() {
            return vec![("Silver".to_owned(), "#c0c0c0".to_owned())];
        }
        let mut colors: Vec<(String, String)> = Vec::new();
        let is_empty = |text: &str| matches!(text, "" | "0");
        for item in setting.split(',').filter(|item| !is_empty(item)) {
            let mut parts = item.split('|');
            let name = parts.next().unwrap_or_default();
            let color = parts.next().unwrap_or(name);
            let name = if is_empty(name) { color } else { name };
            if color == color::DEFAULT {
                continue;
            }
            match colors.iter_mut().find(|(known, _)| known == name) {
                Some(known) => color.clone_into(&mut known.1),
                None => colors.push((name.to_owned(), color.to_owned())),
            }
        }
        let mut seen = HashSet::new();
        colors.retain(|(_, color)| seen.insert(color.clone()));
        colors
    }

    /// What the template function `config($name)` gives: the value of a
    /// getter, or else of a setting.
    pub fn template_value(&self, name: &str) -> Value {
        match name {
            "loginFormActive" => Value::Bool(self.is_login_form_active()),
            "passwordResetActive" => Value::Bool(self.is_password_reset_active()),
            "themeAllowAvatarUrls" => Value::Bool(self.is_on("theme.avatar_url")),
            "selfRegistrationActive" => Value::Bool(self.is_self_registration_active()),
            "theme.calendar.background_color" => color::DEFAULT.into(),
            "theme.chart.background_color" => "#3c8dbc".into(),
            "theme.chart.border_color" => "#3b8bba".into(),
            "theme.chart.grid_color" => "rgba(0,0,0,.05)".into(),
            "theme.chart.height" => "300".into(),
            "customerDefaultCurrency" => Value::from(self.default_currency()),
            _ => self.find(name),
        }
    }

    /// `getDefaultCurrency()`: the currency without a customer.
    pub fn default_currency(&self) -> String {
        let currency = text(&self.find("defaults.customer.currency"));
        currency.unwrap_or_else(|| "EUR".to_owned())
    }
}
