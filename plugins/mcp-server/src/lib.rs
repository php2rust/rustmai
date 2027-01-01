//! A port of [`McpBundle`](https://github.com/mcbyte-it/kimai-plugin-mcp-server).
//!
//! `/api/mcp` answers to the Model Context Protocol, so that an agent can read
//! the customers, the projects and the activities, and can start and stop the
//! timers of its user.
//!
//! There is one difference: the PHP plugin gives the tags of a record as an
//! object with numbers as names, and not as a list, after it replaced them.

mod controller;
mod failure;
mod output;
mod resolver;
mod schema;
mod server;
mod tools;

use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

/// The plugin.
pub struct Mcp;

impl Plugin for Mcp {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "McpBundle",
            name: "MCP Server",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(
            services,
            dispatcher,
            KernelEvents::REQUEST,
            100,
            leave_api_zone,
        )
    }
}

/// `FosRestZoneSubscriber`: the body of a request to the endpoint is not for
/// the listeners of the API, because the protocol has its own errors.
fn leave_api_zone(_: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    event.get_request().with_mut(|request| {
        let path = request.get_path_info().map_err(throwable)?;
        if path.as_bytes() == controller::PATH.as_bytes() {
            let attributes = request.attributes_mut();
            attributes.set(kimai_rs::api::ZONE_ATTRIBUTE, false.into());
        }
        Ok(())
    })
}
