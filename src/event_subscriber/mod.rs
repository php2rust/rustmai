//! The event subscribers of `src/EventSubscriber`.

pub mod api;
pub mod environment;
pub mod locale;
pub mod login;
pub mod wizard;

use std::sync::Arc;

use symfony_event_dispatcher::{EventDispatcherInterface, EventObject, Listener};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::error::throwable;
use crate::services::Services;

/// Adds all subscribers to the dispatcher of a request.
///
/// # Errors
///
/// The dispatcher refuses a listener.
pub fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    api::register(services, dispatcher)?;
    environment::register(services, dispatcher)?;
    locale::register(services, dispatcher)?;
    login::register(services, dispatcher)?;
    wizard::register(services, dispatcher)
}

/// Adds a listener that gets the event with its own type.
pub(crate) fn listen<C: Send + Sync + 'static, E: EventObject>(
    context: &Arc<C>,
    dispatcher: &dyn EventDispatcherInterface,
    name: &str,
    priority: i64,
    listener: fn(&C, &mut E) -> Result<(), Throwable>,
) -> Result<(), Throwable> {
    let context = Arc::clone(context);
    let closure = Listener::closure(move |event, _, _| match event.downcast_mut::<E>() {
        Some(event) => listener(&context, event).map_err(|error| Box::new(error) as _),
        None => Ok(()),
    });
    dispatcher
        .add_listener(name, closure, priority)
        .map_err(throwable)
}

/// The route that matches the request, or an empty text.
fn route(request: &RequestHandle) -> String {
    use php2rs_compatibility_tools::value::Value;
    let route = request.with(|request| request.attributes().get("_route", Value::Null));
    let route = route.to_php_string().unwrap_or_default();
    route.to_string_lossy().into_owned()
}
