//! `src/Saml`: users of an identity provider sign in with SAML 2.0.

mod authenticator;
mod logout;
mod provider;
pub mod toolkit;

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_http_foundation::exception::Error as FoundationError;
use symfony_http_foundation::request::Request;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::Error;
use symfony_security_core::user::UserRef;
use symfony_security_http::authenticator::passport::Passport;

pub use self::authenticator::SamlAuthenticator;
use self::authenticator::{ATTRIBUTES, SESSION_INDEX};
pub use self::logout::register;
use self::toolkit::settings::Settings;
use self::toolkit::url::{Address, Proxy, Server};
use self::toolkit::{SamlError, logout as slo, messages, metadata};
use crate::doctrine::entity::text;
use crate::error::{message, throwable};
use crate::services::Services;

/// The script that answers all requests of Kimai.
const SCRIPT: &str = "/index.php";

/// `SamlProvider::findUser($token)`: the user with a name, for a plugin that
/// has another way to sign in. An unknown user is made, and the user gets the
/// attributes as after a sign-in with SAML.
///
/// # Errors
///
/// The name is almost that of another user, or the values do not fit.
pub fn find_user(
    services: &Arc<Services>,
    identifier: String,
    attributes: Vec<(String, Vec<String>)>,
) -> Result<UserRef, Error> {
    let login = provider::LoginAttributes {
        identifier,
        attributes,
    };
    provider::SamlProvider(Arc::clone(services)).find_user(&login)
}

/// The attributes of the identity provider for a sign-in with SAML, without
/// the index of the session. Another sign-in has none.
pub fn claims(passport: &Passport) -> Option<PhpArray> {
    let claims = passport.get_attributes().get(&Key::from(ATTRIBUTES))?;
    let mut claims = claims.as_array()?.clone();
    claims.remove(&Key::from(SESSION_INDEX));
    Some(claims)
}

/// `SamlAuthFactory::create()`: the connection to the identity provider for
/// one request.
pub struct Saml {
    pub settings: Settings,
    pub address: Address,
}

/// An error of php-saml, which stops the request.
fn stopped(error: &SamlError) -> Throwable {
    tracing::error!("SAML: {error}");
    message(error.message())
}

/// `time()`.
fn now() -> i64 {
    DateTimeImmutable::now().get_timestamp()
}

/// The variables of a request that php-saml reads.
fn server(request: &Request, has_proxy: bool) -> Server {
    let get = |name: &str| text(&request.server().get(name, Value::Null));
    let path = get("PATH_INFO").unwrap_or_default();
    Server {
        host: get("HTTP_HOST"),
        name: get("SERVER_NAME"),
        port: get("SERVER_PORT"),
        https: get("HTTPS"),
        request_uri: get("REQUEST_URI").unwrap_or_default(),
        query: get("QUERY_STRING").unwrap_or_default(),
        script: get("SCRIPT_NAME").unwrap_or_else(|| SCRIPT.to_owned()) + &path,
        proxy: has_proxy.then(|| Proxy {
            host: get("HTTP_X_FORWARDED_HOST"),
            port: get("HTTP_X_FORWARDED_PORT"),
            protocol: get("HTTP_X_FORWARDED_PROTO"),
        }),
    }
}

impl Saml {
    /// The connection with the settings of the installation.
    ///
    /// # Errors
    ///
    /// The settings are not valid.
    pub fn new(services: &Services) -> Result<Self, Throwable> {
        let connection = services.configuration.find_array("saml.connection");
        let settings = Settings::new(&connection).map_err(|error| stopped(&error))?;
        let request = services.request_stack.get_main_request();
        let request = request.ok_or_else(|| message("There is no request."))?;
        // The headers of a proxy count only if it is one that the installation
        // trusts.
        let server = request.with(|request| -> Result<_, FoundationError> {
            let has_proxy = request.is_from_trusted_proxy()?;
            Ok(server(request, has_proxy))
        });
        let address = Address::new(server.map_err(throwable)?, &settings.base_url);
        Ok(Self { settings, address })
    }

    /// `login($returnTo, [], false, false, true)`: the address of the identity
    /// provider with a request for a sign-in.
    ///
    /// # Errors
    ///
    /// The key or the address is not valid.
    pub fn login(&self, target: &str) -> Result<String, Throwable> {
        let id = messages::new_id().map_err(|error| stopped(&error))?;
        let request = messages::sign_in_request(&self.settings, &id, now());
        let is_signed = self.settings.security.signs_requests;
        self.send(
            &self.settings.idp.sign_on_url,
            &request,
            Some(target),
            is_signed,
        )
    }

    /// `logout(null, [], $nameId, $sessionIndex, true)`: the address with a
    /// request to sign a user out; none if the identity provider has no such
    /// address.
    ///
    /// # Errors
    ///
    /// See [`Self::login`].
    pub fn logout(
        &self,
        name: &str,
        session_index: Option<&str>,
    ) -> Result<Option<String>, Throwable> {
        let Some(url) = &self.settings.idp.logout_url else {
            return Ok(None);
        };
        let id = messages::new_id().map_err(|error| stopped(&error))?;
        let request = messages::sign_out_request(&self.settings, &id, now(), name, session_index);
        let is_signed = self.settings.security.signs_logout_requests;
        self.send(
            url,
            &request.map_err(|error| stopped(&error))?,
            None,
            is_signed,
        )
        .map(Some)
    }

    /// Without a target, the address of the request is the state.
    fn send(
        &self,
        url: &str,
        request: &str,
        target: Option<&str>,
        is_signed: bool,
    ) -> Result<String, Throwable> {
        let own = self.address.routed();
        let state = target.filter(|target| !toolkit::is_empty(target));
        let state = Some(state.unwrap_or(&own));
        let (settings, address) = (&self.settings, &self.address);
        slo::send(
            settings,
            address,
            url,
            "SAMLRequest",
            request,
            state,
            is_signed,
        )
        .map_err(|error| stopped(&error))
    }

    /// `getSettings()->getSPMetadata()`.
    ///
    /// # Errors
    ///
    /// The settings want a signature and have no valid key.
    pub fn metadata(&self) -> Result<String, Throwable> {
        let id = messages::new_id().map_err(|error| stopped(&error))?;
        metadata::metadata(&self.settings, &id, now()).map_err(|error| stopped(&error))
    }
}
