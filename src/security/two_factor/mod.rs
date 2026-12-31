//! The login with a second factor: the parts of scheb/2fa-bundle that the
//! firewall uses, and `src/Security/TwoFactorCondition.php`.
//!
//! After the right password, a user with a second factor gets a
//! [`TwoFactorToken`]: it has no roles, and all pages except the form for the
//! code are closed. The right code changes it to the token of the login.
//!
//! Not ported, because the application does not use them: trusted devices,
//! backup codes, more than one factor for one login, and the events of the
//! bundle.

mod authenticator;
mod listeners;
mod token;
pub mod totp;
mod voters;

use std::sync::{Arc, Weak};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_event_dispatcher::{Event, EventDispatcherInterface, EventObject};
use symfony_http_foundation::exception::Error as RequestError;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::{RequestHandle, RequestStack};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::response_handle;
use symfony_security_core::authentication::token::storage::TokenStorageInterface;
use symfony_security_core::authentication::token::{TokenInterface as _, TokenRef};
use symfony_security_core::authorization::access_decision_manager::{
    AccessDecisionManagerInterface, MultipleAttributes,
};
use symfony_security_core::authorization::voter::authenticated_voter::PUBLIC_ACCESS;
use symfony_security_core::exception::{Class, Error};
use symfony_security_core::user::UserRef;
use symfony_security_http::access_map::AccessMapInterface;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::firewall::firewall_listener_interface::FirewallListenerInterface;
use symfony_security_http::http_utils::HttpUtils;
use symfony_security_http::security_request_attributes::SecurityRequestAttributes;
use symfony_security_http::util::target_path_trait::save_target_path;

use self::authenticator::TwoFactorAuthenticator;
use self::listeners::TwoFactorAccessListener;
pub use self::token::CLASS as TOKEN_CLASS;
use self::token::TwoFactorToken;
use self::totp::TotpProvider;
pub use self::voters::{TrustResolver, TwoFactorInProgressVoter, authenticated_voter};
use super::FIREWALL;
use crate::error::throwable;
use crate::services::Services;

/// The route of the form for the code (`auth_form_path`).
const FORM_ROUTE: &str = "2fa_login";
/// The route that gets the code (`check_path`).
const CHECK_ROUTE: &str = "2fa_login_check";
/// The route of the logout.
const LOGOUT_ROUTE: &str = "logout";
/// `auth_code_parameter_name`.
const CODE_PARAMETER: &str = "_auth_code";
/// `time_limit`: the seconds that the user has for the code.
const TIME_LIMIT: i64 = 300;
/// The attribute of the token with the time of the password.
const INITIATED_AT: &str = "initiated_at";
/// The attribute of the token of a user who gets a remember-me cookie.
const USE_REMEMBER_ME: &str = "use_remember_me";
/// `TwoFactorAuthenticator::FLAG_2FA_COMPLETE`.
const COMPLETE: &str = "2fa_complete";
const NOT_IN_PROGRESS: &str = "User is not in a two-factor authentication process.";

/// The time of this moment in seconds.
fn now() -> i64 {
    DateTimeImmutable::now().get_timestamp()
}

/// `TwoFactorProviderInterface`: a kind of second factor.
pub trait Provider: Send + Sync {
    /// The name in the token and on the form.
    fn name(&self) -> &'static str;

    /// `beginAuthentication($context)`: whether the user has this factor.
    ///
    /// # Errors
    ///
    /// The settings of the user are not complete.
    fn is_active(&self, user: &UserRef) -> Result<bool, Error>;

    /// `validateAuthenticationCode($user, $authenticationCode)`.
    ///
    /// # Errors
    ///
    /// The code cannot be compared.
    fn is_valid_code(&self, user: &UserRef, code: &str) -> Result<bool, Error>;
}

/// The two-factor login of the firewall.
pub struct TwoFactor {
    providers: Vec<Box<dyn Provider>>,
    /// Weak, because the dispatcher holds the listeners of this object.
    dispatcher: Weak<dyn EventDispatcherInterface>,
    token_storage: Arc<dyn TokenStorageInterface>,
    http_utils: Arc<HttpUtils>,
    request_stack: RequestStack,
    access_map: Arc<dyn AccessMapInterface>,
    decisions: Arc<dyn AccessDecisionManagerInterface>,
    secret: String,
}

/// `TwoFactorAuthenticationEvent` with the name `TwoFactorAuthenticationEvents::
/// FAILURE`: the password was right, but not the code.
pub struct TwoFactorFailureEvent {
    parent: Event,
    pub request: RequestHandle,
    /// `getToken()->getUserIdentifier()`.
    pub user: String,
}

impl TwoFactorFailureEvent {
    /// The name of the event.
    pub const NAME: &str = "scheb_two_factor.authentication.failure";
}

impl EventObject for TwoFactorFailureEvent {
    fn class(&self) -> &'static str {
        "Scheb\\TwoFactorBundle\\Security\\TwoFactor\\Event\\TwoFactorAuthenticationEvent"
    }

    fn is_propagation_stopped(&self) -> bool {
        self.parent.is_propagation_stopped()
    }
}

/// `AccessDeniedException` for a request.
fn access_denied(message: &str, request: &RequestHandle) -> Throwable {
    let mut error = Error::access_denied(message);
    if let Class::AccessDenied(denied) = &mut error.class {
        denied.subject = RequestObject::value(request.clone());
    }
    throwable(error)
}

/// `[PUBLIC_ACCESS] === $attributes`.
fn is_public(attributes: Option<&PhpArray>) -> bool {
    attributes.is_some_and(|attributes| {
        let mut values = attributes.values();
        values.next() == Some(&Value::from(PUBLIC_ACCESS)) && values.next().is_none()
    })
}

impl TwoFactor {
    /// The two-factor login with the services of a request.
    pub fn new(
        services: &Services,
        dispatcher: &Arc<dyn EventDispatcherInterface>,
        access_map: Arc<dyn AccessMapInterface>,
    ) -> Self {
        Self {
            dispatcher: Arc::downgrade(dispatcher),
            providers: vec![Box::new(TotpProvider(services.config().data_dir.clone()))],
            token_storage: Arc::clone(&services.token_storage) as _,
            http_utils: Arc::clone(&services.http_utils),
            request_stack: services.request_stack.clone(),
            access_map,
            decisions: Arc::clone(&services.access_decision_manager) as _,
            secret: services.secret().to_owned(),
        }
    }

    /// Adds the listeners of the login and of the pages.
    ///
    /// # Errors
    ///
    /// The dispatcher refuses a listener.
    pub fn register(
        self: &Arc<Self>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listeners::register(self, dispatcher)
    }

    /// The authenticator for the code.
    pub fn authenticator(self: &Arc<Self>) -> Arc<dyn AuthenticatorInterface> {
        Arc::new(TwoFactorAuthenticator(Arc::clone(self)))
    }

    /// The listener of the firewall that closes the pages.
    pub fn access_listener(self: &Arc<Self>) -> Arc<dyn FirewallListenerInterface> {
        Arc::new(TwoFactorAccessListener(Arc::clone(self)))
    }

    /// `dispatchTwoFactorAuthenticationEvent(FAILURE, $request, $token)`.
    fn report_failure(&self, request: &RequestHandle) -> Result<(), Throwable> {
        let (Some(dispatcher), Some(token)) = (self.dispatcher.upgrade(), self.current_token()?)
        else {
            return Ok(());
        };
        let mut event = TwoFactorFailureEvent {
            parent: Event::default(),
            request: request.clone(),
            user: token.get_user_identifier(),
        };
        let result = dispatcher.dispatch(&mut event, Some(TwoFactorFailureEvent::NAME));
        result.map(drop).map_err(Arc::from)
    }

    /// The token of the user, if the login is in progress.
    fn current_token(&self) -> Result<Option<Arc<TwoFactorToken>>, Throwable> {
        let token = self.token_storage.get_token().map_err(throwable)?;
        Ok(token.and_then(TwoFactorToken::of))
    }

    fn provider(&self, name: &str) -> Option<&dyn Provider> {
        let mut providers = self.providers.iter().map(|provider| &**provider);
        providers.find(|provider| provider.name() == name)
    }

    fn is_path(&self, request: &RequestHandle, route: &str) -> Result<bool, Throwable> {
        request.with_mut(|request| {
            self.http_utils
                .check_request_path(request, route.as_bytes())
        })
    }

    /// `isAuthFormRequest($request)`.
    fn is_form_request(&self, request: &RequestHandle) -> Result<bool, Throwable> {
        self.is_path(request, FORM_ROUTE)
    }

    /// `isCheckPathRequest($request)`.
    fn is_check_request(&self, request: &RequestHandle) -> Result<bool, Throwable> {
        let is_post = request.with_mut(|request| request.is_method("POST"));
        Ok(is_post.map_err(throwable)? && self.is_path(request, CHECK_ROUTE)?)
    }

    fn redirect(&self, request: &RequestHandle, path: &[u8]) -> Result<ResponseHandle, Throwable> {
        let response = request
            .with_mut(|request| self.http_utils.create_redirect_response(request, path, 302))?;
        Ok(response_handle(Response::from(response)))
    }

    /// `terminateIfExpired($request, $token)`: a user who took too long has to
    /// type the password again.
    fn check_time_limit(
        &self,
        request: &RequestHandle,
        token: &TwoFactorToken,
    ) -> Result<(), Throwable> {
        let Ok(Value::Int(initiated_at)) = token.get_attribute(INITIATED_AT) else {
            return Ok(());
        };
        if now() - initiated_at < TIME_LIMIT {
            return Ok(());
        }
        self.token_storage.set_token(None).map_err(throwable)?;
        if request.with(|request| request.has_session(false)) {
            let session = request.with_mut(Request::get_session).map_err(throwable)?;
            session.migrate(true, None).map_err(throwable)?;
        }
        tracing::info!("Two-factor authentication time limit exceeded, terminating 2FA session.");
        let message = "Two-factor authentication time limit exceeded.";
        Err(access_denied(message, request))
    }

    /// `isPubliclyAccessible($request)`.
    fn is_public_page(&self, request: &RequestHandle) -> Result<bool, Throwable> {
        let (attributes, _) = self.access_map.get_patterns(request)?;
        Ok(is_public(attributes.as_ref()))
    }

    /// `isAccessible($request, $token)`: the user can always sign out.
    fn is_accessible(&self, request: &RequestHandle, token: &TokenRef) -> Result<bool, Throwable> {
        let (attributes, _) = self.access_map.get_patterns(request)?;
        if is_public(attributes.as_ref()) {
            return Ok(true);
        }
        if let Some(attributes) = attributes {
            let attributes: Vec<_> = attributes.values().cloned().collect();
            let subject = RequestObject::value(request.clone());
            let is_granted = self.decisions.decide_allowing(
                token,
                &attributes,
                &subject,
                None,
                MultipleAttributes::Allow,
            );
            if is_granted.map_err(throwable)? {
                return Ok(true);
            }
        }
        self.is_path(request, LOGOUT_ROUTE)
    }

    /// `onAuthenticationRequired($request, $token)`: shows the form, and
    /// continues with this page after it.
    fn ask_for_code(&self, request: &RequestHandle) -> Result<ResponseHandle, Throwable> {
        if !self.is_check_request(request)? {
            let page = request.with_mut(|request| {
                let is_page = request.has_session(false)
                    && request.is_method_safe()?
                    && !request.is_xml_http_request();
                is_page
                    .then(|| Ok::<_, RequestError>((request.get_session()?, request.get_uri()?)))
                    .transpose()
            });
            if let Some((session, address)) = page.map_err(throwable)? {
                save_target_path(&*session, FIREWALL, address).map_err(throwable)?;
            }
        }
        self.redirect(request, FORM_ROUTE.as_bytes())
    }

    /// The variables of the form, as `getTemplateVars()` makes them.
    ///
    /// # Errors
    ///
    /// The user is not in such a login.
    pub fn form_variables(
        token: Option<TokenRef>,
        request: &RequestHandle,
        logout_path: impl FnOnce() -> Result<PhpString, Throwable>,
    ) -> Result<PhpArray, Throwable> {
        let denied = || throwable(Error::access_denied(NOT_IN_PROGRESS));
        let token = token.and_then(TwoFactorToken::of).ok_or_else(denied)?;
        let preferred = request.with(|request| request.query().get("preferProvider", Value::Null));
        if let Value::String(preferred) = preferred.map_err(throwable)? {
            token.prefer_provider(&preferred.to_string_lossy());
        }
        let provider = token.current_provider().ok_or_else(denied)?;
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        let key = SecurityRequestAttributes::AUTHENTICATION_ERROR;
        let error = session.get(key, Value::Null).map_err(throwable)?;
        let error = symfony_security_core::exception_object::ExceptionObject::of(&error).cloned();
        if error.is_some() {
            session.remove(key).map_err(throwable)?;
        }
        let message = error.as_ref().map(Error::message_key);
        let logout_path = logout_path()?;
        Ok(php_array![
            "twoFactorProvider" => provider,
            "availableTwoFactorProviders" => token.providers(),
            "authenticationError" => message.map_or(Value::Null, Value::from),
            "authenticationErrorData" => error.map_or(Value::Null, |error| error.message_data().into()),
            "displayTrustedOption" => false,
            "authCodeParameterName" => CODE_PARAMETER,
            "trustedParameterName" => "_trusted",
            "isCsrfProtectionEnabled" => false,
            "csrfParameterName" => "_csrf_token",
            "csrfTokenId" => "two_factor",
            "checkPathRoute" => CHECK_ROUTE,
            "checkPathUrl" => Value::Null,
            "logoutPath" => logout_path,
        ])
    }
}

/// `TwoFactorToken::__unserialize($data)`, for the session.
///
/// # Errors
///
/// The data is not of such a token.
pub fn token_from_session(data: &PhpArray) -> Result<Object, Thrown> {
    TwoFactorToken::unserialize(data)
}
