//! `src/Saml/SamlAuthenticator.php`, `src/Saml/SamlToken.php` and the two
//! handlers in `src/Saml/Security`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::HttpKernelInterface;
use symfony_security_core::Error;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::exception::Class;
use symfony_security_http::authentication::authentication_handlers::{
    AuthenticationFailureHandlerInterface as _, AuthenticationSuccessHandlerInterface as _,
};
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authentication::default_authentication_failure_handler::DefaultAuthenticationFailureHandler;
use symfony_security_http::authentication::default_authentication_success_handler::DefaultAuthenticationSuccessHandler;
use symfony_security_http::authenticator::passport::Passport;
use symfony_security_http::authenticator::passport::badge::remember_me_badge::RememberMeBadge;
use symfony_security_http::authenticator::passport::badge::user_badge::UserBadge;
use symfony_security_http::authenticator::token::PostAuthenticationToken;

use super::provider::{LoginAttributes, SamlProvider};
use super::toolkit::CLOCK_DRIFT;
use super::toolkit::response::{Failure, SignIn, read};
use super::{Saml, now, stopped};
use crate::doctrine::entity::text;
use crate::error::{message, throwable};
use crate::one_time::is_used;
use crate::security::FIREWALL;
use crate::services::Services;

const CLASS: &str = "App\\Saml\\SamlAuthenticator";
/// The directory for the ids that were used, in the directory of the data.
const DIRECTORY: &str = "saml";
/// `REPLAY_FALLBACK_LIFETIME`, in seconds.
const FALLBACK_LIFETIME: i64 = 86_400;
/// The shortest time, in seconds, against wrong clocks.
const MIN_LIFETIME: i64 = 60;

/// `check_path`.
const CHECK_ROUTE: &str = "saml_acs";
/// `login_path`.
const LOGIN_ROUTE: &str = "saml_login";
/// The attribute of the token with the session at the identity provider. Only
/// a token of this authenticator has it.
pub(super) const SESSION_INDEX: &str = "sessionIndex";
/// The attribute of a passport with the attributes for the token.
pub(super) const ATTRIBUTES: &str = "saml_attributes";

/// `SamlAuthenticator`.
pub struct SamlAuthenticator {
    services: Arc<Services>,
    success: DefaultAuthenticationSuccessHandler,
    failure: DefaultAuthenticationFailureHandler,
}

impl SamlAuthenticator {
    /// The authenticator of a request.
    pub fn new(services: &Arc<Services>, kernel: Arc<dyn HttpKernelInterface>) -> Self {
        let http_utils = &services.http_utils;
        let options = php_array![
            "default_target_path" => "homepage",
            "login_path" => LOGIN_ROUTE,
        ];
        let success =
            DefaultAuthenticationSuccessHandler::new(Arc::clone(http_utils), &options, None);
        success.set_firewall_name(FIREWALL);
        let options = php_array!["failure_path" => "login", "login_path" => LOGIN_ROUTE];
        let failure = DefaultAuthenticationFailureHandler::new(
            kernel,
            Arc::clone(http_utils),
            &options,
            None,
            Some(FIREWALL.to_owned()),
        );
        Self {
            services: Arc::clone(services),
            success,
            failure,
        }
    }

    /// `processResponse()` and `isReplayedResponse()`.
    fn sign_in(&self, request: &RequestHandle) -> Result<SignIn, Throwable> {
        let saml = Saml::new(&self.services)?;
        let field = request.with(|request| request.request().get("SAMLResponse", Value::Null));
        let field = text(&field.map_err(throwable)?)
            .ok_or_else(|| message("SAML Response not found, Only supported HTTP_POST Binding"))?;
        let sign_in = match read(&saml.settings, &saml.address, &field, now()) {
            Ok(sign_in) => sign_in,
            Err(Failure::Invalid(error)) => return Err(refused(error.message())),
            Err(Failure::Thrown(error)) => return Err(stopped(&error)),
        };
        let ids = [&sign_in.id, &sign_in.assertion_id];
        let ids = ids.into_iter().flatten().map(String::as_str);
        let ids: Vec<_> = ids.filter(|id| !id.is_empty()).collect();
        let data = &self.services.config().data_dir;
        let now = now();
        let end = sign_in.not_on_or_after;
        let end = end.map_or(now + FALLBACK_LIFETIME, |end| end + CLOCK_DRIFT);
        let end = end.max(now + MIN_LIFETIME);
        let is_replayed =
            ids.is_empty() || is_used(data, DIRECTORY, &ids, end, now).map_err(throwable)?;
        if is_replayed {
            return Err(refused("SAML response was already used"));
        }
        Ok(sign_in)
    }

    /// `determineTargetUrl($request)` of `SamlAuthenticationSuccessHandler`
    /// for the state that the identity provider sends back.
    fn target(&self, request: &RequestHandle) -> Result<Option<String>, Throwable> {
        let state = request.with(|request| {
            let state = request.request().get("RelayState", Value::Null)?;
            if state.is_null() {
                request.query().get("RelayState", Value::Null)
            } else {
                Ok(state)
            }
        });
        let Some(state) = text(&state.map_err(throwable)?) else {
            return Ok(None);
        };
        let Some(state) = parse_url(state.as_bytes()) else {
            return Ok(None);
        };
        let part =
            |part: Option<Vec<u8>>| part.map(|part| String::from_utf8_lossy(&part).into_owned());
        // Only the path counts, so that no address leads to another server.
        let is_path = |path: &String| {
            path.starts_with('/') && !path.starts_with("//") && !path.contains('\\')
        };
        let Some(path) = part(state.path).filter(is_path) else {
            return Ok(None);
        };
        let http_utils = &self.services.http_utils;
        let url = |path: &str| {
            let url = request.with_mut(|request| http_utils.generate_uri(request, path.as_bytes()));
            url.map(|url| url.to_string_lossy().into_owned())
        };
        let (target, login) = (url(&path)?, url(LOGIN_ROUTE)?);
        let is_other_host = match (part(state.scheme), part(state.host)) {
            (Some(scheme), Some(host)) if scheme.starts_with("http") => {
                !target.starts_with(&format!("{scheme}://{host}"))
            }
            _ => false,
        };
        // The address of the sign-in as the target is a loop without an end.
        Ok((!is_other_host && target != login).then_some(target))
    }
}

/// An `AuthenticationException`.
fn refused(message: &str) -> Throwable {
    tracing::error!("SAML login failed: {message}");
    throwable(Error::new(Class::Authentication, message))
}

/// `setAttributes($attributes)`, with the index of the session.
fn attributes(sign_in: &SignIn) -> PhpArray {
    let attributes = sign_in.attributes.iter().map(|(name, values)| {
        let values = values.iter().map(|value| Value::from(value.as_str()));
        (
            Key::from(name.as_str()),
            Value::Array(PhpArray::list(values)),
        )
    });
    let mut attributes: PhpArray = attributes.collect();
    let index = sign_in.session_index.as_deref();
    attributes.insert(
        Key::from(SESSION_INDEX),
        index.map_or(Value::Null, Value::from),
    );
    attributes
}

impl AuthenticatorInterface for SamlAuthenticator {
    fn class(&self) -> &str {
        CLASS
    }

    fn supports(&self, request: &RequestHandle) -> Result<Option<bool>, Throwable> {
        if !self.services.configuration.is_saml_active() {
            return Ok(Some(false));
        }
        request.with_mut(|request| {
            if !request.is_method("POST").map_err(throwable)? {
                return Ok(Some(false));
            }
            let http_utils = &self.services.http_utils;
            http_utils
                .check_request_path(request, CHECK_ROUTE.as_bytes())
                .map(Some)
        })
    }

    fn authenticate(&self, request: &RequestHandle) -> Result<Passport, Throwable> {
        let sign_in = self.sign_in(request)?;
        let setting = text(&self.services.configuration.find("saml.usernameAttribute"));
        let name = match &setting {
            Some(name) => {
                let mut attributes = sign_in.attributes.iter();
                let attribute = attributes.find(|(attribute, _)| attribute == name);
                let (_, values) = attribute.ok_or_else(|| {
                    refused(&format!("Attribute '{name}' not found in SAML data"))
                })?;
                values.first().cloned()
            }
            None => sign_in.name_id.clone(),
        };
        let name = name.ok_or_else(|| message("The SAML response has no name of a user"))?;
        let attributes = attributes(&sign_in);
        let provider = SamlProvider(Arc::clone(&self.services));
        let login = LoginAttributes {
            identifier: name.clone(),
            attributes: sign_in.attributes,
        };
        let badge = UserBadge::with_loader(&name, move |_, _| provider.find_user(&login).map(Some));
        let badge = badge.map_err(throwable)?;
        let remember_me = Arc::new(RememberMeBadge::default());
        let mut passport = Passport::self_validating(badge, vec![remember_me]);
        passport.set_attribute(ATTRIBUTES, Value::Array(attributes));
        Ok(passport)
    }

    fn create_token(&self, passport: &mut Passport, firewall: &str) -> Result<TokenRef, Throwable> {
        let user = passport.get_user().map_err(throwable)?;
        let roles = user.get_roles();
        let token = PostAuthenticationToken::new(user, firewall, roles).map_err(throwable)?;
        let token = token.into_ref();
        let attributes = passport.get_attributes().get(&Key::from(ATTRIBUTES));
        if let Some(Value::Array(attributes)) = attributes {
            token
                .set_attributes(attributes.clone())
                .map_err(throwable)?;
        }
        Ok(token)
    }

    fn on_authentication_success(
        &self,
        request: &RequestHandle,
        token: &TokenRef,
        _: &str,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        let Some(target) = self.target(request)? else {
            return self.success.on_authentication_success(request, token);
        };
        let http_utils = &self.services.http_utils;
        let response = request.with_mut(|request| {
            http_utils.create_redirect_response(request, target.as_bytes(), 302)
        });
        Ok(Some(ResponseHandle::new(Response::from(response?))))
    }

    fn on_authentication_failure(
        &self,
        request: &RequestHandle,
        exception: &Error,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        self.failure
            .on_authentication_failure(request, exception)
            .map(Some)
    }
}
