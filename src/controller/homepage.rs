//! `src/Controller/HomepageController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{action, locale, redirect_to};
use crate::error::throwable;
use crate::locales;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\HomepageController";
/// The page when the user has no other one.
const DEFAULT_ROUTE: &str = "timesheet";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "homepage", Vec::new(), homepage))
}

/// `homepage()`: a redirect to the first page that has a URL.
fn homepage(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let request_locale = locale(request);
    let user = services.current_user()?;
    let language = user
        .as_ref()
        .map_or(locales::DEFAULT, |user| user.language());
    let mut candidates = Vec::new();
    if let Some(route) = user
        .as_ref()
        .and_then(|user| user.preference("login_initial_view"))
    {
        for locale in [language, &request_locale, locales::DEFAULT] {
            candidates.push((route, locale));
        }
    }
    candidates.push((DEFAULT_ROUTE, language));
    candidates.push((DEFAULT_ROUTE, &request_locale));

    for (route, locale) in candidates {
        if let Ok(url) = services.router.localized(route, locale) {
            return redirect_to(url, 302);
        }
    }
    let url = services
        .router
        .localized(DEFAULT_ROUTE, locales::DEFAULT)
        .map_err(throwable)?;
    redirect_to(url, 302)
}
