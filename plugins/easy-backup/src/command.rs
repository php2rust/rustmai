//! `Command/EasyBackupBackupCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS};
use php2rs_compatibility_tools::value::Thrown;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::backup::Backups;

/// `EasyBackup:backup`.
pub(crate) struct Create;

impl ConsoleCommand for Create {
    fn definition(&self) -> Definition {
        Definition::new("EasyBackup:backup", "Creates a new backup.")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help("This command allows you to create a new backup e.g. via cronjob.");
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let failure = |text| ConsoleError::Thrown(Thrown::new("RuntimeException", text, 0));
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let backups = Backups::new(&services).map_err(failure)?;
        style.writeln(backups.create().map_err(failure)?.as_str())?;
        Ok(SUCCESS)
    }
}
