//! `src/Command/VersionCommand.php` and `src/Command/PluginCommand.php`.

use symfony_console::command::command::Command;
use symfony_console::helper::table::{Arr, Row};
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::{ConsoleCommand, Definition, Result, SUCCESS, flag, has_flag};
use crate::constants;
use crate::plugin::PLUGINS;

/// `kimai:version`.
pub struct Version;

impl ConsoleCommand for Version {
    fn definition(&self) -> Definition {
        Definition::new("kimai:version", "Show version information")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        flag(command, "short", "Display the version only")?;
        flag(
            command,
            "number",
            "Display the version identifier only only",
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let version = if has_flag(input, "short")? {
            constants::VERSION.to_owned()
        } else if has_flag(input, "number")? {
            constants::VERSION_ID.to_string()
        } else {
            constants::COPYRIGHT.to_owned()
        };
        SymfonyStyle::new(input, output)?.writeln_all(&[version], 0)?;
        Ok(SUCCESS)
    }
}

/// `kimai:plugins`. A plugin is a part of the program, so there is nothing to
/// install.
pub struct Plugins;

impl ConsoleCommand for Plugins {
    fn definition(&self) -> Definition {
        Definition::new("kimai:plugins", "List the installed plugins")
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut io = SymfonyStyle::new(input, output)?;
        let rows: Vec<Row> = PLUGINS
            .iter()
            .map(|plugin| cells([plugin.id, plugin.name, plugin.version]))
            .collect();
        if rows.is_empty() {
            io.warning(&["No plugins installed"])?;
        } else {
            io.table(["Id", "Name", "Version"].map(Cell::from).into(), rows)?;
        }
        Ok(SUCCESS)
    }
}

/// A row of a table.
pub fn cells<T: Into<Cell>>(texts: impl IntoIterator<Item = T>) -> Row {
    let texts: Vec<Cell> = texts.into_iter().map(Into::into).collect();
    Row::Cells(Arr::list(texts))
}
