//! `Command/RunCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, value,
};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::generator::generate;

/// `Command::INVALID`.
const INVALID: i64 = 2;
const DRY_RUN: &str = "dry-run";
const DATE: &str = "date";

/// `kimai:recurring-timesheet:run`.
pub(crate) struct Run;

impl ConsoleCommand for Run {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:recurring-timesheet:run",
            "Creates all due timesheets of recurring series (run daily via cron)",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Only report what would be created, do not write anything";
        flag(command, DRY_RUN, text)?;
        let text = "Pretend today is the given date (YYYY-MM-DD), useful for testing";
        value(command, DATE, VALUE_REQUIRED, text)?;
        command.set_help(include_str!("help.txt").trim_end());
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let (is_quiet, is_verbose) = (output.is_quiet(), output.is_verbose());
        let mut style = SymfonyStyle::new(input, output)?;
        let is_dry = has_flag(input, DRY_RUN)?;
        let now = match option(input, DATE)?.filter(|date| !date.is_empty()) {
            None => DateTimeImmutable::now(),
            Some(date) => {
                let day = DateTimeImmutable::create_from_format("!Y-m-d", &date, None);
                let day = day.ok().and_then(|day| day.set_time(23, 59, 59, 0).ok());
                let Some(day) = day else {
                    let text = format!("Invalid date \"{date}\", expected format YYYY-MM-DD");
                    style.error(&[&text])?;
                    return Ok(INVALID);
                };
                day
            }
        };
        let environment = Environment::new()?;
        let rows = generate(&environment, &now, is_dry).map_err(ConsoleError::Thrown)?;
        let failed = rows.iter().filter(|row| row.error.is_some()).count();
        let code = if failed == 0 { SUCCESS } else { FAILURE };
        if is_quiet {
            return Ok(code);
        }
        if is_dry {
            style.note(&["Dry run: nothing was saved."])?;
        }
        if is_verbose && !rows.is_empty() {
            let header = ["Series", "Template ID", "User", "Created", "Error"].map(Cell::from);
            let lines = rows.iter().map(|row| {
                cells([
                    row.series.clone(),
                    row.template.to_string(),
                    row.user.clone(),
                    row.created.to_string(),
                    row.error.clone().unwrap_or_default(),
                ])
            });
            style.table(header.into(), lines.collect())?;
        }
        let created: usize = rows.iter().map(|row| row.created).sum();
        let summary = format!(
            "Processed {} recurring series, created {created} timesheet(s), {failed} failed.",
            rows.len()
        );
        if failed == 0 {
            style.success(&[&summary])?;
            return Ok(code);
        }
        style.warning(&[&summary])?;
        for row in &rows {
            if let Some(error) = &row.error {
                let (series, template, user) = (&row.series, row.template, &row.user);
                let text = format!(" - series {series} (template #{template}, {user}): {error}");
                style.text(&[&text])?;
            }
        }
        Ok(code)
    }
}
