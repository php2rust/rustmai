//! A port of [`ArchiveTimesheetsCommandBundle`](https://github.com/district09/kimai_plugin_archive-timesheets-command).
//!
//! `kimai:archive:timesheets` deletes the records before a period.

mod command;

use kimai_rs::command::command;
use kimai_rs::plugin::{Metadata, Plugin};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;

/// The plugin.
pub struct ArchiveTimesheetsCommand;

impl Plugin for ArchiveTimesheetsCommand {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ArchiveTimesheetsCommandBundle",
            name: "ArchiveTimesheetsCommand",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::ArchiveTimesheets)?])
    }
}
