//! A port of [`KimaiSecurityBundle`](https://github.com/district09/kimai_plugin_security).
//!
//! Each answer has headers that protect against frames and against addresses
//! that go to other sites.

use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::event::ResponseEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

/// `onKernelResponse($event)`.
fn add_headers(_: &Services, event: &mut ResponseEvent) -> Result<(), Throwable> {
    if event.is_main_request() {
        let change = |response: &mut Response| {
            let headers = response.headers_mut();
            let policy = "no-referrer, strict-origin-when-cross-origin";
            headers.set(b"Referrer-Policy", policy, true)?;
            headers.set(b"X-Frame-Options", "DENY", true)
        };
        event.get_response().with_mut(change).map_err(throwable)?;
    }
    Ok(())
}

/// The plugin.
pub struct KimaiSecurity;

impl Plugin for KimaiSecurity {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "KimaiSecurityBundle",
            name: "KimaiSecurity",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(
            services,
            dispatcher,
            KernelEvents::RESPONSE,
            200,
            add_headers,
        )
    }
}
