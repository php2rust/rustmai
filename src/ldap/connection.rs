//! `Laminas\Ldap\Ldap` and `Laminas\Ldap\Dn` of laminas/laminas-ldap 2.20
//! (BSD-3-Clause, see `licenses/laminas-ldap-BSD.txt`): the parts that sign a
//! user in and search a directory. The protocol is in `symfony-ldap`.

use std::collections::BTreeMap;
use std::fmt;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value};
use symfony_ldap::php_ldap::{
    Link, OPT_NETWORK_TIMEOUT, OPT_PROTOCOL_VERSION, SERVER_DOWN, Scope, Search,
};

use crate::doctrine::entity::text;

/// `LDAP_OPT_REFERRALS`.
const OPT_REFERRALS: i64 = 0x08;
/// `LdapException::LDAP_SERVER_DOWN`: the code for -1 of the C library.
const X_SERVER_DOWN: i32 = 0x51;
const NO_SUCH_OBJECT: i32 = 0x20;
const OPERATIONS_ERROR: i32 = 0x01;
/// `LdapException::LDAP_X_DOMAIN_MISMATCH`.
const DOMAIN_MISMATCH: i32 = 0x7001;

/// `LdapException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LdapError {
    message: String,
    code: i32,
}

impl LdapError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 0,
        }
    }

    /// An error with a code that no answer of the server gave.
    fn with_code(message: &str, code: i32) -> Self {
        let message = if code > 0 {
            format!("0x{code:x}: {message}")
        } else {
            message.to_owned()
        };
        Self { message, code }
    }

    /// The last error of a connection.
    fn of(link: &Link, message: &str) -> Self {
        // The C library has negative codes for the errors of the client.
        let code = match link.errno() {
            code @ -17..=SERVER_DOWN => X_SERVER_DOWN - code - 1,
            code => code,
        };
        if code == 0 {
            return Self::new(message);
        }
        let mut texts = vec![link.error()];
        let diagnostic = link.diagnostic();
        if !diagnostic.is_empty() && diagnostic != link.error() {
            texts.push(diagnostic);
        }
        let message = format!("0x{code:x} ({}): {message}", texts.join("; "));
        Self { message, code }
    }
}

impl fmt::Display for LdapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LdapError {}

/// An entry of the directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub dn: String,
    /// The values by the names of the attributes, in lower case.
    pub attributes: BTreeMap<String, Vec<PhpString>>,
}

/// The form of a name at a sign-in (`accountCanonicalForm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameForm {
    Dn,
    Username,
    /// `DOMAIN\name`.
    Backslash,
    /// `name@example.com`.
    Principal,
    Unknown(i64),
}

/// `setOptions($options)`: the settings with their types.
#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are independent settings of the administrator"
)]
struct Options {
    host: Option<String>,
    port: i64,
    username: Option<String>,
    password: Option<String>,
    base_dn: Option<String>,
    canonical_form: i64,
    domain: Option<String>,
    short_domain: Option<String>,
    account_filter: Option<String>,
    network_timeout: i64,
    is_ssl: bool,
    has_start_tls: bool,
    requires_dn: bool,
    allows_empty_password: bool,
    follows_referrals: bool,
    splits_names: bool,
}

/// A text that PHP does not take as false.
fn is_truthy(text: &str) -> bool {
    !text.is_empty() && text != "0"
}

impl Options {
    fn new(options: &PhpArray) -> Self {
        let get = |name: &str| options.get(&Key::from(name));
        let string =
            |name: &str| get(name).map(|value| text(value).unwrap_or_default().trim().to_owned());
        let number = |name: &str| get(name).map_or(0, to_int);
        let is_on = |name: &str, default: bool| match get(name) {
            None => default,
            Some(Value::Bool(value)) => *value,
            Some(value) => {
                let value = text(value).unwrap_or_default();
                value == "1" && !matches!(get(name), Some(Value::Int(_)))
                    || value.eq_ignore_ascii_case("true")
            }
        };
        Self {
            host: string("host"),
            port: number("port"),
            username: string("username"),
            password: string("password"),
            base_dn: string("baseDn"),
            canonical_form: number("accountCanonicalForm"),
            domain: string("accountDomainName"),
            short_domain: string("accountDomainNameShort"),
            account_filter: string("accountFilterFormat"),
            network_timeout: number("networkTimeout"),
            is_ssl: is_on("useSsl", false),
            has_start_tls: is_on("useStartTls", false),
            requires_dn: is_on("bindRequiresDn", false),
            allows_empty_password: is_on("allowEmptyPassword", false),
            follows_referrals: is_on("optReferrals", false),
            splits_names: is_on("tryUsernameSplit", true),
        }
    }

    /// `getAccountCanonicalForm()`: without a setting, the domains tell it.
    fn name_form(&self) -> NameForm {
        let is_set = |domain: &Option<String>| domain.as_deref().is_some_and(is_truthy);
        match self.canonical_form {
            0 if is_set(&self.short_domain) => NameForm::Backslash,
            0 if is_set(&self.domain) => NameForm::Principal,
            0 | 2 => NameForm::Username,
            1 => NameForm::Dn,
            3 => NameForm::Backslash,
            4 => NameForm::Principal,
            other => NameForm::Unknown(other),
        }
    }

    /// `splitName($name)`: the domain, if there is one, and the account.
    fn split_name<'a>(&self, name: &'a str) -> (Option<&'a str>, &'a str) {
        if !self.splits_names {
            return (None, name);
        }
        match (name.find('@'), name.find('\\')) {
            (Some(at @ 1..), _) => (Some(&name[at + 1..]), &name[..at]),
            (_, Some(at @ 1..)) => (Some(&name[..at]), &name[at + 1..]),
            _ => (None, name),
        }
    }

    /// `isPossibleAuthority($dname)`.
    fn is_authority(&self, domain: Option<&str>) -> bool {
        let Some(domain) = domain else {
            return true;
        };
        let mut known = [&self.domain, &self.short_domain]
            .into_iter()
            .flatten()
            .peekable();
        known.peek().is_none() || known.any(|known| known.eq_ignore_ascii_case(domain))
    }

    /// `getAccountFilter($acctname)`.
    fn account_filter(&self, name: &str) -> String {
        let (_, account) = self.split_name(name);
        let account = escape(account);
        match self.account_filter.as_deref() {
            Some(format) if is_truthy(format) => format.replacen("%s", &account, 1),
            _ if self.requires_dn => format!("(&(objectClass=posixAccount)(uid={account}))"),
            _ => format!("(&(objectClass=user)(sAMAccountName={account}))"),
        }
    }
}

/// `AbstractFilter::escapeValue($value)`.
fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' | '*' | '(' | ')' | '\0'..='\x1f' => {
                let code = u32::from(character);
                escaped.extend(format!("\\{code:02x}").chars());
            }
            character => escaped.push(character),
        }
    }
    escaped
}

/// `Dn::checkDn($dn)`: the text has the form of a distinguished name.
pub fn is_dn(dn: &str) -> bool {
    #[derive(PartialEq)]
    enum State {
        Key,
        Value,
        Escaped,
    }
    let mut state = State::Key;
    let mut start = 0;
    // The keys of a part with a "+", in lower case.
    let mut keys: Option<Vec<String>> = None;
    let mut last_key = String::new();
    let ends = dn
        .char_indices()
        .map(|(at, character)| (at, Some(character)));
    for (at, character) in ends.chain([(dn.len(), None)]) {
        match (&state, character) {
            (State::Key, Some('=')) => {
                last_key = dn[start..at].trim().to_lowercase();
                if let Some(keys) = &mut keys {
                    if keys.contains(&last_key) {
                        return false;
                    }
                    keys.push(last_key.clone());
                }
                state = State::Value;
            }
            (State::Key, Some(',' | ';' | '+')) | (State::Value, Some('=')) => return false,
            (State::Value, Some('\\')) => state = State::Escaped,
            (State::Value, None | Some(',' | ';' | '+')) => {
                state = State::Key;
                start = at + 1;
                if character == Some('+') {
                    keys.get_or_insert_with(|| vec![last_key.clone()]);
                } else {
                    keys = None;
                }
            }
            (State::Escaped, _) => state = State::Value,
            _ => {}
        }
    }
    state == State::Key && start > 0
}

/// A connection to the directory. The first request opens it.
#[derive(Debug)]
pub struct Connection {
    options: Options,
    address: String,
    link: Option<Link>,
    /// The connection has the rights of a user, or those of nobody.
    is_bound: bool,
}

impl Connection {
    /// The connection with the settings `ldap.connection`.
    pub fn new(options: &PhpArray) -> Self {
        Self {
            options: Options::new(options),
            address: String::new(),
            link: None,
            is_bound: false,
        }
    }

    /// `disconnect()`.
    fn disconnect(&mut self) {
        self.link = None;
        self.is_bound = false;
    }

    /// `connect()`.
    fn connect(&mut self) -> Result<(), LdapError> {
        let options = &self.options;
        let mut is_ssl = options.is_ssl;
        let port = match options.port {
            0 if is_ssl => 636,
            0 => 389,
            port => port,
        };
        let host = options.host.clone().unwrap_or_default();
        if !is_truthy(&host) {
            return Err(LdapError::new("A host parameter is required"));
        }
        let scheme = ["ldap://", "ldaps://", "ldapi://"]
            .into_iter()
            .filter_map(|scheme| host.find(scheme).map(|at| (at, scheme)))
            .min();
        self.address = if let Some((_, scheme)) = scheme {
            is_ssl = scheme == "ldaps://";
            host.clone()
        } else if is_ssl {
            format!("ldaps://{host}:{port}")
        } else {
            format!("ldap://{host}:{port}")
        };

        self.disconnect();
        let Some(mut link) = Link::connect(&self.address) else {
            let message = format!("Failed to connect to LDAP server: {host}:{port}");
            return Err(LdapError::with_code(&message, -1));
        };
        let referrals = i64::from(self.options.follows_referrals);
        link.set_option(OPT_PROTOCOL_VERSION, Value::Int(3));
        link.set_option(OPT_REFERRALS, Value::Int(referrals));
        if self.options.network_timeout != 0 {
            let timeout = Value::Int(self.options.network_timeout);
            link.set_option(OPT_NETWORK_TIMEOUT, timeout);
        }
        if !is_ssl && self.options.has_start_tls && !link.start_tls() {
            return Err(LdapError::of(&link, &format!("{host}:{port}")));
        }
        self.link = Some(link);
        Ok(())
    }

    /// `getCanonicalAccountName($acctname, $form)`.
    fn canonical_name(&mut self, name: &str, form: NameForm) -> Result<String, LdapError> {
        let (domain, account) = self.options.split_name(name);
        if !self.options.is_authority(domain) {
            let message = format!("Binding domain is not an authority for user: {name}");
            return Err(LdapError::with_code(&message, DOMAIN_MISMATCH));
        }
        if !is_truthy(account) {
            return Err(LdapError::new(format!(
                "Invalid account name syntax: {name}"
            )));
        }
        let account = account.to_lowercase();
        let domain = |domain: &Option<String>, option: &str| {
            let domain = domain.clone().filter(|domain| is_truthy(domain));
            domain.ok_or_else(|| LdapError::new(format!("Option required: {option}")))
        };
        match form {
            NameForm::Dn => self.account_dn(name),
            NameForm::Username => Ok(account),
            NameForm::Backslash => {
                let domain = domain(&self.options.short_domain, "accountDomainNameShort")?;
                Ok(format!("{domain}\\{account}"))
            }
            NameForm::Principal => {
                let domain = domain(&self.options.domain, "accountDomainName")?;
                Ok(format!("{account}@{domain}"))
            }
            NameForm::Unknown(form) => Err(LdapError::new(format!(
                "Unknown canonical name form: {form}"
            ))),
        }
    }

    /// `getAccountDn($acctname)`.
    fn account_dn(&mut self, name: &str) -> Result<String, LdapError> {
        if is_dn(name) {
            return Ok(name.to_owned());
        }
        let name = self.canonical_name(name, NameForm::Username)?;
        let base = self.options.base_dn.clone().unwrap_or_default();
        if !is_truthy(&base) {
            return Err(LdapError::new("Base DN not set"));
        }
        let filter = self.options.account_filter(&name);
        let mut found = self.search(&base, &filter, &["dn".to_owned()])?;
        match (found.pop(), found.len()) {
            (Some(entry), 0) => Ok(entry.dn),
            (None, _) => {
                let message = format!("No object found for: {filter}");
                Err(self.last_error(&message, NO_SUCH_OBJECT))
            }
            (Some(_), others) => {
                let count = others + 1;
                let message = format!("Unexpected result count ({count}) for: {filter}");
                Err(self.last_error(&message, OPERATIONS_ERROR))
            }
        }
    }

    /// The last error of the server, or else one with this code.
    fn last_error(&self, message: &str, code: i32) -> LdapError {
        match &self.link {
            Some(link) if link.errno() != 0 => LdapError::of(link, message),
            _ => LdapError::with_code(message, code),
        }
    }

    /// `bind()`: signs in with the user of the settings, or as nobody.
    ///
    /// # Errors
    ///
    /// The server refuses the user, or it does not answer.
    pub fn bind(&mut self) -> Result<(), LdapError> {
        let username = self.options.username.clone();
        let password = self.options.password.clone();
        match username.filter(|name| is_truthy(name)) {
            Some(name) if is_dn(&name) => self.bind_as(Some(&name), password.as_deref()),
            Some(_) if self.options.requires_dn => {
                Err(LdapError::new("Binding requires username in DN form"))
            }
            Some(name) => {
                let name = self.canonical_name(&name, self.options.name_form())?;
                self.bind_as(Some(&name), password.as_deref())
            }
            None => self.bind_as(None, None),
        }
    }

    /// `bind($username, $password)`: signs a user in.
    ///
    /// # Errors
    ///
    /// The server does not know the user, or it refuses the password.
    pub fn bind_user(&mut self, username: &str, password: &str) -> Result<(), LdapError> {
        // A null byte could end the password on the server.
        let password = password.replace('\0', "");
        if !is_truthy(username) {
            return self.bind_as(None, None);
        }
        let name = if is_dn(username) {
            username.to_owned()
        } else if self.options.requires_dn {
            self.account_dn(username)
                .map_err(|error| match error.code {
                    NO_SUCH_OBJECT | DOMAIN_MISMATCH => error,
                    _ => {
                        let message =
                            format!("Failed to retrieve DN for account: {username} [{error}]");
                        LdapError::with_code(&message, OPERATIONS_ERROR)
                    }
                })?
        } else {
            self.canonical_name(username, self.options.name_form())?
        };
        self.bind_as(Some(&name), Some(&password))
    }

    fn bind_as(&mut self, name: Option<&str>, password: Option<&str>) -> Result<(), LdapError> {
        if self.link.is_none() {
            self.connect()?;
        }
        let is_refused =
            name.is_some() && password == Some("") && !self.options.allows_empty_password;
        let error = match &mut self.link {
            // A server takes a name without a password as nobody.
            _ if is_refused => {
                LdapError::new("Empty password not allowed - see allowEmptyPassword option.")
            }
            Some(link) => {
                if link.bind(name, password) {
                    self.is_bound = true;
                    return Ok(());
                }
                match name {
                    Some(name) if link.errno() != SERVER_DOWN => LdapError::of(link, name),
                    _ => LdapError::of(link, &self.address),
                }
            }
            None => LdapError::new(self.address.as_str()),
        };
        self.disconnect();
        Err(error)
    }

    /// `searchEntries($filter, $basedn, SEARCH_SCOPE_SUB, $attributes)`.
    ///
    /// # Errors
    ///
    /// The server refuses the search, or it does not answer.
    pub fn search(
        &mut self,
        base: &str,
        filter: &str,
        attributes: &[String],
    ) -> Result<Vec<Entry>, LdapError> {
        if self.link.is_none() || !self.is_bound {
            self.bind()?;
        }
        let message = format!("searching: {filter}");
        let Some(link) = &mut self.link else {
            return Err(LdapError::new(message));
        };
        let search = Search {
            scope: Scope::Sub,
            base,
            filter,
            attributes,
            attributes_only: false,
            size_limit: 0,
            time_limit: 0,
            deref: 0,
            controls: &[],
        };
        let Some(result) = link.search(&search) else {
            return Err(LdapError::of(link, &message));
        };
        let entries = result.entries.into_iter().map(|entry| Entry {
            dn: entry.dn,
            attributes: entry
                .attributes
                .into_iter()
                .map(|(name, values)| (name.to_ascii_lowercase(), values))
                .collect(),
        });
        Ok(entries.collect())
    }
}
