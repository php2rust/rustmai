//! `login_link` in `config/packages/security.yaml`, and
//! `src/Security/LoginLinkSuccessHandler.php`: a login with a link from a
//! mail.
//!
//! The count of the uses of a link is in the memory of this process, so it
//! starts again when the server starts. The original keeps it in its cache.

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use symfony_cache::adapter::SharedAdapter;
use symfony_cache::array_adapter::ArrayAdapter;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller::ResponseHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::authentication::token::TokenRef;
use symfony_security_core::signature::{ExpiredSignatureStorage, SignatureHasher};
use symfony_security_http::authentication::authentication_handlers::{
    AuthenticationFailureHandlerInterface, AuthenticationSuccessHandlerInterface,
};
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_security_http::authentication::default_authentication_success_handler::DefaultAuthenticationSuccessHandler;
use symfony_security_http::authenticator::login_link_authenticator::LoginLinkAuthenticator;
use symfony_security_http::login_link::login_link_handler::{LoginLinkHandler, LoginLinkOptions};

use super::provider::UserProvider;
use super::{FIREWALL, property_accessor};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::error::throwable;
use crate::repository::user::find_by_identifier;
use crate::services::Services;
use crate::user::User;
use crate::user::entity::{is_password_reset_link, set_requires_password_reset};

/// The route that a login link opens.
const CHECK_ROUTE: &str = "link_login_check";
/// The time in seconds in which a link is valid.
const LIFETIME: i64 = 900;
/// The number of logins with one link.
const MAX_USES: i64 = 3;
/// The purpose of the signature. With it, Kimai and this port accept each
/// other's links.
const PURPOSE: &str = "login_link";

/// The uses of the links. All requests count in the same storage.
static USED_LINKS: LazyLock<SharedAdapter> =
    LazyLock::new(|| SharedAdapter(Arc::new(ArrayAdapter::default())));

/// `security.authenticator.login_link_handler.secured_area`.
///
/// # Errors
///
/// The secret is empty.
pub fn handler(services: &Services) -> Result<LoginLinkHandler, Throwable> {
    let storage = ExpiredSignatureStorage::new(USED_LINKS.clone(), LIFETIME);
    let hasher = SignatureHasher::new(
        Arc::new(property_accessor()),
        ["email", "password", "signatureDate"]
            .map(str::to_owned)
            .into(),
        services.secret().as_bytes(),
        Some(storage),
        Some(MAX_USES),
    );
    let hasher = hasher.map_err(throwable)?.for_purpose(PURPOSE);
    let provider = UserProvider::new(
        Arc::clone(&services.database),
        services.configuration.clone(),
    );
    let options = LoginLinkOptions {
        route_name: Some(CHECK_ROUTE.to_owned()),
        lifetime: LIFETIME,
    };
    let router = Arc::clone(&services.router);
    Ok(LoginLinkHandler::new(
        router,
        Arc::new(provider),
        Arc::new(hasher),
        options,
    ))
}

/// `security.authenticator.login_link.secured_area`.
///
/// # Errors
///
/// See [`handler`].
pub(super) fn authenticator(
    services: &Services,
    failure: Arc<dyn AuthenticationFailureHandlerInterface>,
) -> Result<Arc<dyn AuthenticatorInterface>, Throwable> {
    let options = php_array!["login_path" => "login"];
    let default =
        DefaultAuthenticationSuccessHandler::new(Arc::clone(&services.http_utils), &options, None);
    default.set_firewall_name(FIREWALL);
    let success = LoginLinkSuccessHandler {
        default,
        database: Arc::clone(&services.database),
        configuration: services.configuration.clone(),
    };
    Ok(Arc::new(LoginLinkAuthenticator::new(
        Arc::new(handler(services)?),
        Arc::clone(&services.http_utils),
        Arc::new(success),
        failure,
        Some(CHECK_ROUTE),
        false,
    )))
}

/// `LoginLinkSuccessHandler`: the link of a mail for a forgotten password
/// makes the user set a new one. Each other link is a normal login.
struct LoginLinkSuccessHandler {
    default: DefaultAuthenticationSuccessHandler,
    database: Arc<RequestDatabase>,
    configuration: SystemConfiguration,
}

impl LoginLinkSuccessHandler {
    /// The user of the token, if the link asks for a new password. It ends
    /// the other sessions of the user, and the link is not valid any more.
    fn require_password(&self, username: &str, hash: &str) -> Result<Option<User>, Thrown> {
        let Some(user) = find_by_identifier(self.database.manager()?, username)? else {
            return Ok(None);
        };
        if !is_password_reset_link(&user, hash)? {
            return Ok(None);
        }
        set_requires_password_reset(&user, true)?;
        self.database.store(&user)?;
        let user = User::from_entity(&user)?;
        Ok(Some(user.with_default_preferences(&self.configuration)))
    }
}

impl AuthenticationSuccessHandlerInterface for LoginLinkSuccessHandler {
    fn on_authentication_success(
        &self,
        request: &RequestHandle,
        token: &TokenRef,
    ) -> Result<Option<ResponseHandle>, Throwable> {
        let hash = request.with(|request| request.query().get("hash", Value::Null));
        if let Value::String(hash) = hash.map_err(throwable)?
            && let Some(user) = token.get_user()
        {
            let hash = hash.to_string_lossy();
            let user = self.require_password(&user.get_user_identifier(), &hash);
            if let Some(user) = user.map_err(throwable)? {
                token.set_user(Arc::new(user)).map_err(throwable)?;
            }
        }
        self.default.on_authentication_success(request, token)
    }
}
