//! `Command/ArchiveTimesheetsCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS};
use kimai_rs::repository::query::TimesheetQuery;
use kimai_rs::repository::timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::date_interval::DateInterval;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_OPTIONAL};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

const PERIOD: &str = "preserve-period";

/// `kimai:archive:timesheets`.
pub(crate) struct ArchiveTimesheets;

/// `new \\DateInterval($text)`.
fn interval(text: &str) -> Option<DateInterval> {
    DateInterval::new(text.as_bytes()).ok()?.ok()
}

/// Now, without the period and one more day.
fn last_moment(period: &DateInterval) -> std::result::Result<DateTimeImmutable, Thrown> {
    let end = DateTimeImmutable::now().sub(period);
    let end = end.and_then(|end| end.modify("-1 day"));
    end.map_err(|error| thrown(&error))
}

/// Deletes the records in one transaction.
fn delete(
    manager: &EntityManager,
    records: &[Object],
    mut advance: impl FnMut() -> Result<()>,
) -> Result<()> {
    run_now(manager.begin_transaction()).map_err(ConsoleError::Thrown)?;
    let deleted = records.iter().try_for_each(|record| {
        run_now(manager.remove(record)).map_err(ConsoleError::Thrown)?;
        advance()
    });
    let done = deleted
        .and_then(|()| run_now(manager.flush()).map_err(ConsoleError::Thrown))
        .and_then(|()| run_now(manager.commit()).map_err(ConsoleError::Thrown));
    if done.is_err() {
        run_now(manager.rollback()).map_err(ConsoleError::Thrown)?;
    }
    done
}

impl ConsoleCommand for ArchiveTimesheets {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:archive:timesheets",
            "Archive (remove) timesheets older than the given preserve period.",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.add_option(
            PERIOD,
            Shortcut::One("p"),
            Some(VALUE_OPTIONAL),
            "The period for which to preserve the timesheets, in the PHP DateInterval format \
             (http://php.net/manual/en/dateinterval.construct.php\
             #refsect1-dateinterval.construct-parameters). Defaults to 1 year.",
            Value::from("P1Y"),
            SuggestedValues::default(),
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let period = input
            .get_option(PERIOD)?
            .to_php_string()
            .unwrap_or_default();
        let period = period.to_string_lossy();
        let Some(interval) = interval(&period) else {
            style.error(&[&format!(
                "{period} is not a valid period format. See \
                 http://php.net/manual/en/dateinterval.construct.php\
                 #refsect1-dateinterval.construct-parameters for more information."
            )])?;
            return Ok(FAILURE);
        };
        let services = Environment::new()?.services;
        let mut query = TimesheetQuery::new(None);
        query.end = Some(last_moment(&interval).map_err(ConsoleError::Thrown)?);
        let records = timesheet::find_all(&services.database, &query);
        let records = records.map_err(ConsoleError::Thrown)?;
        let count = i64::try_from(records.len()).unwrap_or(i64::MAX);
        // The original makes a plain `ProgressBar`, without the characters of
        // the style.
        let mut progress = style.create_progress_bar(count, None)?;
        progress.set_bar_character("=");
        progress.set_empty_bar_character("-");
        progress.set_progress_character(">");
        let manager = services.database.manager().map_err(ConsoleError::Thrown)?;
        delete(manager, &records, || {
            progress.advance(1)?;
            style.flush_progress()
        })?;
        Ok(SUCCESS)
    }
}
