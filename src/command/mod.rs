//! `src/Command/`: the console commands.
//!
//! They have the names of the commands of Kimai, so scripts for Kimai also
//! work with this program. The commands for developers and those for the
//! caches of PHP are not ported.

mod environment;
mod information;
mod install;
mod user;
mod user_role;

use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::{Application, SharedCommand};
use symfony_console::attribute::as_command::AsCommand;
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_argument::{OPTIONAL, REQUIRED};
use symfony_console::input::input_option::{Shortcut, VALUE_NONE};
use symfony_console::output::output::OutputInterface;
use symfony_http_kernel::exception::Throwable;

use crate::constants;

type Result<T> = std::result::Result<T, ConsoleError>;

/// `Command::SUCCESS`.
const SUCCESS: i64 = 0;
/// `Command::FAILURE`.
const FAILURE: i64 = 1;

/// The attribute `#[AsCommand]` of a command.
struct Definition {
    name: &'static str,
    description: &'static str,
    alias: Option<&'static str>,
    is_hidden: bool,
}

impl Definition {
    const fn new(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            description,
            alias: None,
            is_hidden: false,
        }
    }
}

/// A command of this program.
trait ConsoleCommand: Send + 'static {
    /// The name and the description.
    fn definition(&self) -> Definition;

    /// `configure()`: the arguments and the options.
    fn configure(&self, _: &mut Command) -> Result<()> {
        Ok(())
    }

    /// `execute($input, $output)`: gives the exit code.
    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64>;
}

/// Gives a command of this program to the console.
struct Handler<T>(T);

impl<T: ConsoleCommand> CommandHandler for Handler<T> {
    fn attribute(&self) -> Option<AsCommand> {
        let definition = self.0.definition();
        Some(AsCommand::with(
            definition.name,
            Some(definition.description),
            definition.alias.as_slice(),
            definition.is_hidden,
            None,
            &[],
        ))
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        self.0.configure(command)
    }

    fn execute(
        &mut self,
        _: &mut Command,
        input: &mut Input,
        output: &mut dyn OutputInterface,
    ) -> Result<i64> {
        self.0.execute(input, output)
    }
}

fn command(command: impl ConsoleCommand) -> Result<SharedCommand> {
    Command::with_handler(Handler(command), None).map(SharedCommand::new)
}

/// The console with all commands.
///
/// # Errors
///
/// The definition of a command is not valid.
pub fn application() -> Result<Application> {
    let mut application = Application::new(constants::SOFTWARE, constants::VERSION);
    application.add_commands(vec![
        command(install::Install)?,
        command(information::Plugins)?,
        command(information::Version)?,
        command(user::Create)?,
        command(user::SetEnabled(true))?,
        command(user::SetEnabled(false))?,
        command(user::SetPassword)?,
        command(user::List)?,
        command(user::LoginLink)?,
        command(user_role::SetRole::Promote)?,
        command(user_role::SetRole::Demote)?,
    ])?;
    Ok(application)
}

/// An error of a service as the error of a command.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn failure(error: Throwable) -> ConsoleError {
    ConsoleError::Runtime(error.to_string())
}

/// `new \InvalidArgumentException($message)`.
fn invalid(message: impl Into<String>) -> ConsoleError {
    let message: String = message.into();
    ConsoleError::Thrown(Thrown::new("InvalidArgumentException", message, 0))
}

/// Adds an argument that must be there.
fn require<'a>(command: &'a mut Command, name: &str, text: &str) -> Result<&'a mut Command> {
    command.add_argument(
        name,
        Some(REQUIRED),
        text,
        Value::Null,
        SuggestedValues::default(),
    )
}

/// Adds an argument that can be absent.
fn allow<'a>(
    command: &'a mut Command,
    name: &str,
    text: &str,
    default: Value,
) -> Result<&'a mut Command> {
    let suggestions = SuggestedValues::default();
    command.add_argument(name, Some(OPTIONAL), text, default, suggestions)
}

/// Adds an option without a value.
fn flag<'a>(command: &'a mut Command, name: &str, text: &str) -> Result<&'a mut Command> {
    command.add_option(
        name,
        Shortcut::None,
        Some(VALUE_NONE),
        text,
        Value::Null,
        SuggestedValues::default(),
    )
}

/// The text of an argument or an option, or nothing for `null`.
fn text(value: &Value) -> Option<String> {
    crate::doctrine::entity::text(value)
}

/// An argument that must be there.
fn argument(input: &Input, name: &str) -> Result<String> {
    Ok(text(&input.get_argument(name)?).unwrap_or_default())
}

/// If an option without a value is given.
fn has_flag(input: &Input, name: &str) -> Result<bool> {
    Ok(input.get_option(name)?.is_truthy())
}
