//! `PasswordResetSubscriber` and `WizardSubscriber`: they send a user to the
//! wizard before any other page.

use std::sync::Arc;

use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::{KernelEvents, response_handle};
use symfony_security_core::user::user_interface::UserInterface as _;

use super::{listen, route};
use crate::controller::{locale, redirect_to};
use crate::error::throwable;
use crate::services::Services;
use crate::user::{ROLE_USER, User};

/// The routes that a user gets before the wizard is complete.
const ALLOWED_ROUTES: [&str; 4] = [
    "logout",
    "login",
    "security_check",
    "user_registration_check_email",
];
/// The first parts of more routes of this kind.
const ALLOWED_PREFIXES: [&str; 2] = ["wizard_", "registration_"];
/// The names of the wizards and their routes, in their order.
const WIZARDS: [(&str, &str); 2] = [("intro", "wizard_intro"), ("profile", "wizard_profile")];

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let name = KernelEvents::REQUEST;
    listen(services, dispatcher, name, -20, require_password_reset)?;
    listen(services, dispatcher, name, -30, require_wizard)
}

/// The user, when the request can go to the wizard.
fn user_for_wizard(
    services: &Services,
    event: &RequestEvent,
    attribute: &str,
) -> Result<Option<User>, Throwable> {
    let request = event.get_request();
    if !event.is_main_request() || services.user()?.is_none() {
        return Ok(None);
    }
    let path = request
        .with_mut(Request::get_path_info)
        .map_err(throwable)?;
    let route = route(request);
    let is_allowed = path.as_bytes().starts_with(b"/api/")
        || ALLOWED_ROUTES.contains(&route.as_str())
        || ALLOWED_PREFIXES
            .iter()
            .any(|prefix| route.starts_with(prefix));
    if is_allowed || !services.is_granted(attribute)? {
        return Ok(None);
    }
    services.current_user()
}

fn send_to(
    services: &Services,
    event: &mut RequestEvent,
    request: &RequestHandle,
    route: &str,
) -> Result<(), Throwable> {
    let url = services
        .router
        .localized(route, &locale(request))
        .map_err(throwable)?;
    event.set_response(response_handle(redirect_to(url, 302)?));
    Ok(())
}

fn require_password_reset(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    let user = user_for_wizard(services, event, "IS_AUTHENTICATED_REMEMBERED")?;
    if !user.is_some_and(|user| user.requires_password_reset()) {
        return Ok(());
    }
    let request = event.get_request().clone();
    send_to(services, event, &request, "wizard_password")
}

fn require_wizard(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    let Some(user) = user_for_wizard(services, event, "IS_AUTHENTICATED_FULLY")? else {
        return Ok(());
    };
    let is_regular = user.get_roles() == [ROLE_USER];
    if is_regular && !services.configuration.find("user.wizard").is_truthy() {
        return Ok(());
    }
    let next = WIZARDS.iter().find(|(name, _)| !user.has_seen_wizard(name));
    let Some((_, route)) = next else {
        return Ok(());
    };
    let request = event.get_request().clone();
    send_to(services, event, &request, route)
}
