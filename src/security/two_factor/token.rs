//! `Security/Authentication/Token/TwoFactorToken.php` of scheb/2fa-bundle.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, PhpString, Thrown, Value,
};
use symfony_security_core::Error;
use symfony_security_core::authentication::token::token_interface::{
    TOKEN_INTERFACE, register_token_class, token_of, token_value,
};
use symfony_security_core::authentication::token::{TokenInterface, TokenRef};
use symfony_security_core::user::UserRef;

use crate::doctrine::entity::text;

/// `TwoFactorToken::class`.
pub const CLASS: &str = "Scheb\\TwoFactorBundle\\Security\\Authentication\\Token\\TwoFactorToken";

/// What changes during the login.
#[derive(Debug, Default)]
struct State {
    attributes: PhpArray,
    /// The names of the active providers; the first one is the current one.
    providers: PhpArray,
    /// The names of the providers whose form the user got.
    prepared: PhpArray,
}

/// The token of a user who gave the right password, but no code yet. It has
/// no roles.
#[derive(Debug)]
pub(super) struct TwoFactorToken {
    authenticated: TokenRef,
    firewall: String,
    state: Mutex<State>,
}

impl TwoFactorToken {
    /// A token around the token of the login.
    pub(super) fn new(authenticated: TokenRef, firewall: &str, providers: Vec<&str>) -> Self {
        Self::with_state(
            authenticated,
            firewall.to_owned(),
            State {
                providers: PhpArray::list(providers.into_iter().map(Value::from)),
                ..State::default()
            },
        )
    }

    fn with_state(authenticated: TokenRef, firewall: String, state: State) -> Self {
        register_token_class::<Self>();
        Self {
            authenticated,
            firewall,
            state: Mutex::new(state),
        }
    }

    /// The two-factor token that a token is.
    pub(super) fn of(token: TokenRef) -> Option<Arc<Self>> {
        let token: Arc<dyn Any + Send + Sync> = token;
        token.downcast().ok()
    }

    /// `__unserialize($data)`.
    pub(super) fn unserialize(data: &PhpArray) -> Result<Object, Thrown> {
        let item = |index: i64| data.get(&Key::Int(index)).cloned().unwrap_or_default();
        let list = |index| match item(index) {
            Value::Array(items) => items,
            _ => PhpArray::new(),
        };
        let authenticated = token_of(&item(0)).ok_or_else(|| {
            Thrown::new("TypeError", "The two-factor token holds no other token.", 0)
        })?;
        let state = State {
            attributes: list(3),
            providers: list(4),
            prepared: list(5),
        };
        let firewall = text(&item(2)).unwrap_or_default();
        Ok(Arc::new(Self::with_state(authenticated, firewall, state)))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `getAuthenticatedToken()`.
    pub(super) const fn authenticated(&self) -> &TokenRef {
        &self.authenticated
    }

    /// `getTwoFactorProviders()`.
    pub(super) fn providers(&self) -> PhpArray {
        self.state().providers.clone()
    }

    /// `getCurrentTwoFactorProvider()`.
    pub(super) fn current_provider(&self) -> Option<String> {
        self.state().providers.values().next().and_then(text)
    }

    /// `preferTwoFactorProvider($preferredProvider)`. An unknown name changes
    /// nothing, because each caller ignores the exception.
    pub(super) fn prefer_provider(&self, preferred: &str) {
        let mut state = self.state();
        let mut names: Vec<_> = state.providers.values().filter_map(text).collect();
        if let Some(position) = names.iter().position(|name| name == preferred) {
            let name = names.remove(position);
            names.insert(0, name);
            state.providers = PhpArray::list(names.into_iter().map(Value::from));
        }
    }

    /// `isTwoFactorProviderPrepared($providerName)`.
    pub(super) fn is_prepared(&self, provider: &str) -> bool {
        let state = self.state();
        let prepared = state.prepared.get(&Key::from(provider));
        prepared.is_some_and(Value::is_truthy)
    }

    /// `setTwoFactorProviderPrepared($providerName)`.
    pub(super) fn set_prepared(&self, provider: &str) {
        self.state().prepared.insert(provider, Value::Bool(true));
    }
}

impl TokenInterface for TwoFactorToken {
    fn to_string(&self) -> String {
        self.get_user_identifier()
    }

    fn get_user_identifier(&self) -> String {
        self.authenticated.get_user_identifier()
    }

    /// The user has no rights before the login is complete.
    fn get_role_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_user(&self) -> Option<UserRef> {
        self.authenticated.get_user()
    }

    fn set_user(&self, user: UserRef) -> Result<(), Error> {
        self.authenticated.set_user(user)
    }

    fn get_attributes(&self) -> PhpArray {
        self.state().attributes.clone()
    }

    fn set_attributes(&self, attributes: PhpArray) -> Result<(), Error> {
        self.state().attributes = attributes;
        Ok(())
    }

    fn has_attribute(&self, name: &str) -> bool {
        self.state().attributes.contains_key(&Key::from(name))
    }

    fn get_attribute(&self, name: &str) -> Result<Value, Error> {
        let value = self.state().attributes.get(&Key::from(name)).cloned();
        value.ok_or_else(|| {
            let message = format!("This token has no \"{name}\" attribute.");
            Error::php("InvalidArgumentException", message)
        })
    }

    fn set_attribute(&self, name: &str, value: Value) -> Result<(), Error> {
        self.state().attributes.insert(name, value);
        Ok(())
    }

    /// `__serialize()`. The second item is the code, which is never stored.
    fn serialize_data(&self) -> PhpArray {
        let state = self.state();
        PhpArray::list([
            token_value(&self.authenticated),
            Value::Null,
            Value::from(self.firewall.as_str()),
            state.attributes.clone().into(),
            state.providers.clone().into(),
            state.prepared.clone().into(),
        ])
    }

    fn firewall_name(&self) -> Option<String> {
        Some(self.firewall.clone())
    }
}

impl PhpObject for TwoFactorToken {
    fn class(&self) -> &str {
        CLASS
    }

    fn properties(&self) -> PhpArray {
        self.serialize_data()
    }

    fn magic_serialize(&self) -> Option<PhpArray> {
        Some(self.serialize_data())
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(self.get_user_identifier().into())
    }

    fn instance_of(&self, class: &str) -> bool {
        [TOKEN_INTERFACE, "Stringable"]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(class.trim_start_matches('\\')))
    }
}
