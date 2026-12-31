//! `src/Command/InstallCommand.php`: makes the database, or changes the one
//! of an older version.

use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::environment::config;
use super::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, flag};
use crate::constants;
use crate::doctrine::{Database, exception};
use crate::migrations::{Event, KIMAI, Migrations, Migrator};
use crate::plugin::plugins;

/// `kimai:install`, which is also `kimai:update`.
pub struct Install;

impl ConsoleCommand for Install {
    fn definition(&self) -> Definition {
        Definition {
            alias: Some("kimai:update"),
            ..Definition::new("kimai:install", "Install or update the database")
        }
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        flag(
            command,
            "no-cache",
            "Has no effect: this program has no cache on the disk",
        )?;
        command.set_help(
            "This command makes the database that DATABASE_URL names and its tables. \
             It also changes the tables of an older version.",
        );
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut io = SymfonyStyle::new(input, output)?;
        io.text(&["Start installation ..."])?;
        let database = Database::new(&config()?.database_url).map_err(ConsoleError::Thrown)?;
        match database.create() {
            Ok(None) => {}
            Ok(Some(name)) => io.text(&[&format!("Created database <comment>{name}</comment>")])?,
            Err(error) => {
                let message = error.message.to_string_lossy();
                io.error(&[&format!("Failed to create database: {message}")])?;
                return Ok(FAILURE);
            }
        }
        io.text(&["Creating database ..."])?;
        if let Err(error) = migrate(&database, KIMAI, &mut io) {
            io.error(&[&format!(
                "Failed to set migration status: {}",
                error.message()
            )])?;
            return Ok(FAILURE);
        }
        for plugin in plugins() {
            let (id, Some(migrations)) = (plugin.metadata().id, plugin.migrations()) else {
                continue;
            };
            io.text(&[&format!(
                "Installing the plugin <comment>{id}</comment> ..."
            )])?;
            if let Err(error) = migrate(&database, migrations, &mut io) {
                let message = error.message();
                io.error(&[&format!(
                    "Failed to install database for plugin {id}. {message}"
                )])?;
                return Ok(FAILURE);
            }
        }
        io.success(&[&format!(
            "Successfully installed {} version {} 🎉",
            constants::SOFTWARE,
            constants::VERSION
        )])?;
        Ok(SUCCESS)
    }
}

/// Tells about the migrations.
fn show(io: &mut SymfonyStyle<'_>, event: &Event<'_>) -> Result<()> {
    match event {
        Event::Start(last) => io.text(&[&format!("Migrating up to {last}")]),
        Event::Unknown(names) => {
            io.warning(&[&format!(
                "You have {} previously executed migrations in the database that are not \
                 registered migrations.",
                names.len()
            )])?;
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            io.listing(&names)
        }
        Event::Warning(warning) => io.warning(&[warning]),
    }
}

/// `doctrine:migrations:migrate --allow-no-migration`.
fn migrate(database: &Database, migrations: Migrations, io: &mut SymfonyStyle<'_>) -> Result<()> {
    let manager = database.entity_manager().map_err(ConsoleError::Thrown)?;
    let migrator = Migrator::new(manager.get_connection(), migrations);
    let summary = migrator
        .migrate(|event| show(io, &event).map_err(|error| exception(error.message())))
        .map_err(ConsoleError::Thrown)?;
    if summary.migrations == 0 {
        return io.text(&["The database is already at the latest version."]);
    }
    io.text(&[&format!(
        "{} migrations executed, {} sql queries",
        summary.migrations, summary.statements
    )])
}
