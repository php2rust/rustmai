//! A port of [`AutoRefreshBundle`](https://github.com/6801318d8d/AutoRefreshBundle).
//!
//! An open page shows the changes that the user made on another device.
//!
//! A page listens to `/auto-refresh/events` for the news about the time records of
//! the user, and it also asks the API every 60 seconds (`AUTO_REFRESH_SECONDS`).

mod marker;

use std::env;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, PageView, Place, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::php::with_output;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::streamed_response::{self, CallbackOrChunks, echo, flush};
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::event::TerminateEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use twig::Error;

use crate::marker::ChangeMarker;

const CLASS: &str = "KimaiPlugin\\AutoRefreshBundle\\Controller\\StreamController";
/// The place of the settings in the script.
const SETTINGS: &str = "__AUTO_REFRESH_CONFIG__";
/// The attribute of a request with the users whose records it changed.
const USERS: &str = "_auto_refresh_users";
/// The seconds between two questions of a page to the API.
const INTERVAL: i64 = 60;
const MIN_INTERVAL: i64 = 10;
/// The page connects again after this time.
const DURATION: Duration = Duration::from_secs(300);
/// A line without a meaning shows if the page is still there.
const PING: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_secs(1);

/// The file for a user.
fn marker(services: &Services, user: i64) -> ChangeMarker {
    ChangeMarker::new(&services.config().data_dir, user)
}

/// Sends the news until the page closes.
fn stream(marker: &ChangeMarker) {
    let mut last = marker.read();
    echo("retry: 2000\n\n");
    flush();
    let start = Instant::now();
    let mut ping = start;
    while start.elapsed() < DURATION && !with_output(|output| output.connection_aborted) {
        sleep(PAUSE);
        let current = marker.read();
        if current != last {
            echo(format!("event: change\ndata: {current}\n\n"));
            last = current;
        } else if ping.elapsed() >= PING {
            echo(": ping\n\n");
        } else {
            continue;
        }
        flush();
        ping = Instant::now();
    }
}

/// `__invoke($request, $marker, $connection)`.
fn events(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let marker = marker(services, signed_in(services)?.id());
    // The answer takes minutes. Until then, other requests of the user need the
    // session, and nobody needs the connection to the database.
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    if session.is_started() {
        session.save().map_err(throwable)?;
    }
    let manager = services.database.manager().map_err(throwable)?;
    manager.get_connection().close();

    let callback = CallbackOrChunks::Callback(Arc::new(move || {
        stream(&marker);
        Ok(())
    }));
    let headers = [
        ("Content-Type", "text/event-stream; charset=utf-8"),
        ("Cache-Control", "no-cache, no-transform"),
        ("X-Accel-Buffering", "no"),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    streamed_response::new(callback, 200, headers).map_err(throwable)
}

/// `onJavascript($event)`.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    if page.user.is_none() || !(page.is_granted)("view_own_timesheet", &Value::Null)? {
        return Ok(String::new());
    }
    let interval = env::var("AUTO_REFRESH_SECONDS").ok();
    let interval = interval.and_then(|interval| interval.trim().parse().ok());
    let settings = php_array![
        "url" => page.path("get_timesheets", PhpArray::new())?,
        "stream" => page.path("auto_refresh_events", PhpArray::new())?,
        "interval" => interval.unwrap_or(INTERVAL).max(MIN_INTERVAL),
    ];
    let settings = PageView::script_value(&settings.into())?;
    let script = include_str!("script.html");
    let (start, end) = script.split_once(SETTINGS).unwrap_or_default();
    Ok([start, &settings, end].concat())
}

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

/// `flush()`.
#[expect(clippy::unnecessary_wraps, reason = "`listen` takes such a function")]
fn on_terminate(services: &Services, event: &mut TerminateEvent) -> Result<(), Throwable> {
    let request = event.get_request();
    let users = request.with(|request| request.attributes().get(USERS, Value::Null));
    for user in users.as_array().into_iter().flat_map(PhpArray::values) {
        marker(services, to_int(user)).mark();
    }
    Ok(())
}

/// The plugin.
pub struct AutoRefresh;

impl Plugin for AutoRefresh {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AutoRefreshBundle",
            name: "Auto refresh",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "__invoke", vec![], events);
        vec![Class::new(CLASS).with_method(action)]
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Javascript => script(page),
            _ => Ok(String::new()),
        }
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
