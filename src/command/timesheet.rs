//! `src/Command/TimesheetStopAllCommand.php`.

use symfony_console::ConsoleError;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::environment::Environment;
use super::{ConsoleCommand, Definition, Result, SUCCESS, failure};
use crate::locales;
use crate::user::User;

/// `kimai:timesheet:stop-all`.
pub struct StopAll;

impl ConsoleCommand for StopAll {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:timesheet:stop-all",
            "Stop all running timesheets immediately",
        )
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let nobody = User::guest(locales::DEFAULT);
        let service = environment
            .services
            .timesheet_service(&environment.request, &nobody)
            .map_err(failure)?;
        let count = service.stop_all().map_err(ConsoleError::Thrown)?;
        if !output.is_quiet() {
            let message = format!("Stopped {count} timesheet records.");
            SymfonyStyle::new(input, output)?.success(&[&message])?;
        }
        Ok(SUCCESS)
    }
}
