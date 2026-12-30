//! `UserEnvironmentSubscriber`: the locale and the time zone of the user are
//! the default ones for the request.

use std::sync::Arc;

use php2rs_compatibility_tools::date::date_default_timezone_set;
use php2rs_compatibility_tools::intl::Locale;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

use super::listen;
use crate::controller::locale;
use crate::locales;
use crate::services::Services;

/// The time zone of PHP when the server has no other setting.
const TIMEZONE: &str = "UTC";

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    // The thread can have the values of an earlier request.
    Locale::set_default(locales::DEFAULT);
    date_default_timezone_set(TIMEZONE);
    listen(
        services,
        dispatcher,
        KernelEvents::REQUEST,
        -10,
        prepare_environment,
    )
}

fn prepare_environment(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    if let Some(user) = services.current_user()? {
        Locale::set_default(user.locale());
        date_default_timezone_set(user.request_timezone());
    } else {
        Locale::set_default(&locale(event.get_request()));
    }
    Ok(())
}
