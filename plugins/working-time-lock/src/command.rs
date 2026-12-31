//! `Command/LockMonthsCommand.php` and `Command/UnlockMonthsCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, value,
};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::repository::user::find_by_identifier;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{Object, Thrown};
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::lock::{Failure, Lock, check_approver};

/// `Command::INVALID`.
const INVALID: i64 = 2;
const APPLY: &str = "apply";
const USER: &str = "user";
const FROM: &str = "from";
const THROUGH: &str = "through";
const APPROVED_BY: &str = "approved-by";
const UNLOCKED_BY: &str = "unlocked-by";

/// Why a command stops.
enum Stop {
    Failure(Failure),
    Console(ConsoleError),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Failure(failure)
    }
}

impl From<ConsoleError> for Stop {
    fn from(error: ConsoleError) -> Self {
        Self::Console(error)
    }
}

/// Shows the text of a refusal, which is in English in each terminal.
fn finish(style: &mut SymfonyStyle<'_>, result: std::result::Result<i64, Stop>) -> Result<i64> {
    match result {
        Ok(code) => Ok(code),
        Err(Stop::Console(error)) => Err(error),
        Err(Stop::Failure(failure)) => {
            let text = failure.text("en").map_err(ConsoleError::Thrown)?;
            style.error(&[&text])?;
            Ok(FAILURE)
        }
    }
}

/// `resolve($identifier)`.
fn resolve(database: &RequestDatabase, name: &str) -> Result<Option<Object>> {
    let find =
        || -> std::result::Result<_, Thrown> { find_by_identifier(database.manager()?, name) };
    find().map_err(ConsoleError::Thrown)
}

fn user(entity: &Object) -> Result<User> {
    User::from_entity(entity).map_err(ConsoleError::Thrown)
}

/// The values of the options, if each has one.
fn required<const N: usize>(input: &Input, names: [&str; N]) -> Result<Option<[String; N]>> {
    let mut values = [const { String::new() }; N];
    for (value, name) in values.iter_mut().zip(names) {
        *value = option(input, name)?.unwrap_or_default();
    }
    Ok(Some(values).filter(|values| values.iter().all(|value| !value.is_empty())))
}

/// `kimai:working-time-lock:lock`.
pub(crate) struct LockMonths;

impl ConsoleCommand for LockMonths {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:working-time-lock:lock",
            "Snapshot and lock a range of completed working-time months for one user",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        for (name, text) in [
            (USER, "Target username or email"),
            (FROM, "First month to lock (YYYY-MM)"),
            (THROUGH, "Last month to lock (YYYY-MM)"),
            (APPROVED_BY, "Approver username or email"),
        ] {
            value(command, name, VALUE_REQUIRED, text)?;
        }
        let text = "Persist the snapshots; without this flag the command is a dry-run";
        flag(command, APPLY, text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let names = [USER, APPROVED_BY, FROM, THROUGH];
        let Some([target, approver, from, through]) = required(input, names)? else {
            style.error(&["Options --user, --from, --through and --approved-by are required."])?;
            return Ok(INVALID);
        };
        let services = Environment::new()?.services;
        let database = &services.database;
        let (target, approver) = (resolve(database, &target)?, resolve(database, &approver)?);
        let (Some(target), Some(approver)) = (&target, &approver) else {
            let missing = if target.is_none() {
                "Target"
            } else {
                "Approver"
            };
            style.error(&[&format!("{missing} user was not found.")])?;
            return Ok(FAILURE);
        };
        let approver = user(approver)?;
        let mut run = || -> std::result::Result<i64, Stop> {
            check_approver(&approver)?;
            let lock = Lock::new(database, target, None).map_err(Failure::Thrown)?;
            let range = lock.range(&from, &through)?;
            lock.check_range(&range)?;
            let states = lock.preview(&range)?;
            let rows = states.iter().map(|state| {
                let text = if state.is_locked {
                    "already locked"
                } else {
                    "will lock"
                };
                cells([
                    state.label.clone(),
                    text.to_owned(),
                    state.expected(),
                    state.actual(),
                ])
            });
            let header = ["Month", "State", "Expected", "Actual"].map(Cell::from);
            style.table(header.into(), rows.collect())?;
            if !has_flag(input, APPLY)? {
                let pending = states.iter().filter(|state| !state.is_locked).count();
                style.note(&[&format!(
                    "Dry-run only: {pending} month(s) would be locked. Restore the OLD contract \
                     values before running again with --apply."
                )])?;
                return Ok(SUCCESS);
            }
            let locked = lock.lock(&approver, &range)?;
            let name = lock.target.username();
            style.success(&[&format!("Locked {locked} month(s) for {name}.")])?;
            Ok(SUCCESS)
        };
        let result = run();
        finish(&mut style, result)
    }
}

/// `kimai:working-time-lock:unlock`.
pub(crate) struct UnlockMonths;

impl ConsoleCommand for UnlockMonths {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:working-time-lock:unlock",
            "Unlock one month and every later locked working-time month for one user",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        for (name, text) in [
            (USER, "Target username or email"),
            (FROM, "First month to unlock (YYYY-MM)"),
            (UNLOCKED_BY, "Administrator username or email"),
        ] {
            value(command, name, VALUE_REQUIRED, text)?;
        }
        let text = "Delete the snapshots; without this flag the command is a dry-run";
        flag(command, APPLY, text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let Some([target, actor, from]) = required(input, [USER, UNLOCKED_BY, FROM])? else {
            style.error(&["Options --user, --from and --unlocked-by are required."])?;
            return Ok(INVALID);
        };
        let services = Environment::new()?.services;
        let database = &services.database;
        let (target, actor) = (resolve(database, &target)?, resolve(database, &actor)?);
        let (Some(target), Some(actor)) = (&target, &actor) else {
            let missing = if target.is_none() {
                "Target user"
            } else {
                "Unlocking administrator"
            };
            style.error(&[&format!("{missing} was not found.")])?;
            return Ok(FAILURE);
        };
        let actor = user(actor)?;
        let mut run = || -> std::result::Result<i64, Stop> {
            check_approver(&actor)?;
            let lock = Lock::new(database, target, None).map_err(Failure::Thrown)?;
            let from = lock.month(&from)?;
            let states = lock.preview_unlock(&from)?;
            if states.is_empty() {
                style.note(&["There are no locked months at or after the selected month."])?;
                return Ok(SUCCESS);
            }
            let labels = states.iter().map(|state| state.label.as_str());
            style.listing(&labels.collect::<Vec<_>>())?;
            if !has_flag(input, APPLY)? {
                style.warning(
                    &["Dry-run only. Unlocking deletes historical snapshots and \
                                 enables recalculation."],
                )?;
                return Ok(SUCCESS);
            }
            let unlocked = lock.unlock(&actor, &from)?;
            let name = lock.target.username();
            style.success(&[&format!("Unlocked {unlocked} month(s) for {name}.")])?;
            Ok(SUCCESS)
        };
        let result = run();
        finish(&mut style, result)
    }
}
