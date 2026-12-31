//! `Command/RetainerBookCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, value,
};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::booking::{Status, book};
use crate::settings::Settings;

/// `Command::INVALID`.
const INVALID: i64 = 2;
const MONTH: &str = "month";
const DRY_RUN: &str = "dry-run";
const FORCE: &str = "force";

/// `happiness:retainer:book`. It can run each day.
pub(crate) struct Book;

impl ConsoleCommand for Book {
    fn definition(&self) -> Definition {
        Definition::new(
            "happiness:retainer:book",
            "Book the monthly retainer hour on all projects with the retainer checkbox enabled",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Month to book (YYYY-MM), defaults to the current month";
        value(command, MONTH, VALUE_REQUIRED, text)?;
        flag(command, DRY_RUN, "Only show what would be booked")?;
        let text = "Ignore the enabled flag and the configured day of month";
        flag(command, FORCE, text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let environment = Environment::new()?;
        let settings = Settings(&environment.services.configuration);
        let now = DateTimeImmutable::now();
        if !has_flag(input, FORCE)? {
            if !settings.is_enabled() {
                style.note(&["Retainer booking is disabled."])?;
                return Ok(SUCCESS);
            }
            let day = settings.day_of_month();
            if now.format("j") != day.to_string() {
                let text =
                    format!("Today is not the configured booking day ({day}), nothing to do.");
                style.note(&[&text])?;
                return Ok(SUCCESS);
            }
        }
        let month = match option(input, MONTH)? {
            None => now,
            Some(month) => {
                let Ok(month) = DateTimeImmutable::create_from_format("!Y-m", &month, None) else {
                    style.error(&["Invalid --month, expected format YYYY-MM."])?;
                    return Ok(INVALID);
                };
                month
            }
        };
        let rows = match book(&environment, &month, has_flag(input, DRY_RUN)?) {
            Ok(rows) => rows,
            Err(error) => {
                let text = error.downcast_ref::<Thrown>().map_or_else(
                    || error.to_string(),
                    |error| error.message.to_string_lossy().into_owned(),
                );
                style.error(&[&text])?;
                return Ok(FAILURE);
            }
        };
        if rows.is_empty() {
            style.note(&["No projects have the retainer checkbox enabled."])?;
            return Ok(SUCCESS);
        }
        let header = ["Project", "Status", "Message"].map(Cell::from);
        let lines = rows.iter().map(|row| {
            cells([
                row.project.clone(),
                row.status.name().to_owned(),
                row.message.clone(),
            ])
        });
        style.table(header.into(), lines.collect())?;
        let has_failed = rows.iter().any(|row| row.status == Status::Failed);
        Ok(if has_failed { FAILURE } else { SUCCESS })
    }
}
