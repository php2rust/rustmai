//! A port of [`AppPushBundle`](https://github.com/6801318d8d/AppPushBundle).
//!
//! Tells the apps of a user at once when the time records change: with a message
//! to the endpoints that the apps registered (`UnifiedPush`), or in a stream that
//! an app keeps open.
//!
//! The commands do not send messages.

mod controller;
mod marker;
mod pusher;
mod servers;
mod store;

use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::event::TerminateEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

use crate::marker::ChangeMarker;
use crate::pusher::push;

/// The attribute of a request with the users whose records it changed.
const USERS: &str = "_app_push_users";

/// `note($timesheet)`: remembers the users until the changes are stored.
fn note(event: &Event<'_>) -> Result<(), Thrown> {
    let services = event.services();
    let request = services.and_then(|services| services.request_stack.get_main_request());
    let Some(request) = request else {
        return Ok(());
    };
    for record in event.records {
        if let Some(user) = related(record, "user")? {
            let user = id(&user)?;
            request.with_mut(|request| {
                let attributes = request.attributes_mut();
                let users = attributes.get(USERS, Value::Null);
                let mut users = users.as_array().cloned().unwrap_or_default();
                users.insert(Key::from(user), Value::Int(user));
                attributes.set(USERS, users.into());
            });
        }
    }
    Ok(())
}

/// `flush()`: after the answer, so that an app reads the new data.
#[expect(clippy::unnecessary_wraps, reason = "`listen` takes such a function")]
fn on_terminate(services: &Services, event: &mut TerminateEvent) -> Result<(), Throwable> {
    let request = event.get_request();
    let users = request.with(|request| request.attributes().get(USERS, Value::Null));
    let users = users.as_array().into_iter().flat_map(PhpArray::values);
    let users: Vec<_> = users.map(to_int).collect();
    if users.is_empty() {
        return Ok(());
    }
    let data = &services.config().data_dir;
    for &user in &users {
        ChangeMarker::new(data, user).mark();
    }
    push(data, &users);
    Ok(())
}

/// The plugin.
pub struct AppPush;

impl Plugin for AppPush {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AppPushBundle",
            name: "App push",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        controller::classes(services)
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let is_change = matches!(
            event.moment,
            Moment::CreatePost
                | Moment::UpdatePost
                | Moment::StopPost
                | Moment::DuplicatePost
                | Moment::RestartPost
                | Moment::Delete
                | Moment::UpdateMultiplePost
                | Moment::DeleteMultiple
        );
        if event.kind == Kind::Timesheet && is_change {
            note(event)?;
        }
        Ok(())
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(
            services,
            dispatcher,
            KernelEvents::TERMINATE,
            0,
            on_terminate,
        )
    }
}
