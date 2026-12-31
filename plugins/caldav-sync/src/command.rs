//! `Command/SyncCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, flag, has_flag};
use symfony_console::command::command::{Command, INVALID};
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;

use crate::settings::Settings;
use crate::sync::CalendarSync;

/// `caldav-sync:sync`.
pub(crate) struct Sync;

impl ConsoleCommand for Sync {
    fn definition(&self) -> Definition {
        Definition::new(
            "caldav-sync:sync",
            "Bring the CalDAV calendar in line with all finished timesheets",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Only count what would be written and deleted";
        flag(command, "dry-run", text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let Some(settings) = Settings::from_environment() else {
            let text = "CALDAV_SYNC_URL is not set: nothing to synchronise";
            output.writeln(&format!("<error>{text}</error>"))?;
            return Ok(INVALID);
        };
        let is_dry_run = has_flag(input, "dry-run")?;
        let environment = Environment::new()?;
        let counts = CalendarSync::new(&environment.services, &settings)
            .and_then(|mut sync| sync.sync_all(is_dry_run));
        let counts = match counts {
            Ok(counts) => counts,
            Err(error) => {
                output.writeln(&format!("<error>{error}</error>"))?;
                return Ok(FAILURE);
            }
        };
        let start = if is_dry_run { "[dry run] " } else { "" };
        output.writeln(&format!(
            "{start}{}: {} written, {} unchanged, {} deleted",
            settings.url, counts.written, counts.unchanged, counts.deleted
        ))?;
        Ok(SUCCESS)
    }
}
