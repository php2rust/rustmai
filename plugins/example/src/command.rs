//! `example:count`: shows the number of the events.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS};
use symfony_console::ConsoleError;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::event_log;

pub(crate) struct Count;

impl ConsoleCommand for Count {
    fn definition(&self) -> Definition {
        Definition::new("example:count", "Shows the number of the events")
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let services = Environment::new()?.services;
        let count = event_log::count(&services.database).map_err(ConsoleError::Thrown)?;
        SymfonyStyle::new(input, output)?.writeln_all(&[&count.to_string()], 0)?;
        Ok(SUCCESS)
    }
}
