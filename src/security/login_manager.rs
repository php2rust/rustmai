//! `src/User/LoginManager.php`: signs a user in without a form.

use std::sync::Arc;

use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::authentication::token::username_password_token::UsernamePasswordToken;
use symfony_security_core::user::user_checker_interface::UserCheckerInterface as _;
use symfony_security_core::user::user_interface::{UserInterface as _, UserRef};
use symfony_security_http::session::{
    SessionAuthenticationStrategy, SessionAuthenticationStrategyInterface as _,
};

use super::FIREWALL;
use super::provider::UserChecker;
use crate::error::throwable;
use crate::services::Services;
use crate::user::User;

/// `logInUser($user)`.
///
/// # Errors
///
/// The user is not enabled, or the session or the database does not work.
pub fn log_in(services: &Services, request: &RequestHandle, user: User) -> Result<(), Throwable> {
    let roles = user.get_roles();
    let user = Arc::new(user);
    let reference: UserRef = Arc::clone(&user) as _;
    UserChecker.check_pre_auth(&reference).map_err(throwable)?;
    let token = UsernamePasswordToken::new(reference, FIREWALL, roles).map_err(throwable)?;
    let token = Arc::new(token) as _;
    let strategy = SessionAuthenticationStrategy::new(
        SessionAuthenticationStrategy::MIGRATE,
        Some(Arc::clone(&services.csrf_storage) as _),
    );
    strategy.on_authentication(request, &token)?;
    services
        .token_storage
        .set_token(Some(token))
        .map_err(throwable)?;
    // `LastLoginSubscriber`.
    user.update_last_login(&services.database)
        .map_err(throwable)
}
