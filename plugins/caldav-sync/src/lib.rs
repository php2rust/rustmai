//! A port of [`CalDavSyncBundle`](https://github.com/6801318d8d/CalDavSyncBundle).
//!
//! Copies the finished time records into a calendar when they change, and a
//! command compares the whole calendar.
//!
//! The commands of the program do not change the calendar when they change a
//! record: use `caldav-sync:sync`.

mod client;
mod colors;
mod command;
mod event;
mod settings;
mod sync;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::event::TerminateEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

use crate::settings::Settings;
use crate::sync::CalendarSync;

/// The attribute of a request with the ids of the records that it changed.
const RECORDS: &str = "_caldav_sync_records";

/// `touch($timesheet)`: remembers the records until the changes are stored.
fn touch(event: &Event<'_>) -> Result<(), Thrown> {
    let services = event.services();
    let request = services.and_then(|services| services.request_stack.get_main_request());
    let Some(request) = request else {
        return Ok(());
    };
    for record in event.records {
        if let Some(id) = id_of(record)? {
            request.with_mut(|request| {
                let attributes = request.attributes_mut();
                let records = attributes.get(RECORDS, Value::Null);
                let mut records = records.as_array().cloned().unwrap_or_default();
                records.insert(Key::from(id), Value::Int(id));
                attributes.set(RECORDS, records.into());
            });
        }
    }
    Ok(())
}

/// `flush()`: after the answer.
#[expect(clippy::unnecessary_wraps, reason = "`listen` takes such a function")]
fn on_terminate(services: &Services, event: &mut TerminateEvent) -> Result<(), Throwable> {
    let request = event.get_request();
    let records = request.with(|request| request.attributes().get(RECORDS, Value::Null));
    let records = records.as_array().into_iter().flat_map(PhpArray::values);
    let records: Vec<_> = records.map(to_int).collect();
    if records.is_empty() {
        return Ok(());
    }
    if let Some(settings) = Settings::from_environment() {
        let result = CalendarSync::new(services, &settings);
        if let Err(error) = result.and_then(|mut sync| sync.flush(&records)) {
            tracing::error!("caldav_sync: {error}");
        }
    }
    Ok(())
}

/// The plugin.
pub struct CalDavSync;

impl Plugin for CalDavSync {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CalDavSyncBundle",
            name: "CalDAV sync",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Sync)?])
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
            touch(event)?;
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
