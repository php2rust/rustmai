//! `Command/RemindCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, option, value};
use kimai_rs::doctrine::entity::{read, read_text};
use kimai_rs::repository::user::find_by_identifier;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Thrown;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::reminders::Reminders;
use crate::sender::Sender;

/// `kimai:whatsapp:remind`.
pub(crate) struct Remind;

/// Sends a test message to an enabled user. The reason when there is none.
fn test(
    services: &Services,
    reminders: &Reminders<'_>,
    name: &str,
) -> std::result::Result<Option<String>, Thrown> {
    let user = find_by_identifier(services.database.manager()?, name)?;
    if let Some(user) = user
        && read(&user, "enabled")?.is_truthy()
        // An e-mail address finds a user too.
        && read_text(&user, "username")?.to_lowercase() == name.to_lowercase()
    {
        return reminders.test(&user);
    }
    Ok(Some("There is no user with this name.".to_owned()))
}

impl ConsoleCommand for Remind {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:whatsapp:remind",
            "Reminds people on WhatsApp of a timer that runs too long and of a working day \
             without time",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Only send a test message to the user with this name";
        value(command, "test", VALUE_REQUIRED, text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let services = Environment::new()?.services;
        let sender = Sender::new(&services);
        if let Some(missing) = sender.missing() {
            let text = format!("{missing} See System > Settings > WhatsApp reminders.");
            SymfonyStyle::new(input, output)?.error(&[&text])?;
            return Ok(FAILURE);
        }
        let reminders = Reminders::new(&services, &sender);
        if let Some(name) = option(input, "test")? {
            let reason = test(&services, &reminders, &name).map_err(ConsoleError::Thrown)?;
            let mut style = SymfonyStyle::new(input, output)?;
            if let Some(reason) = reason {
                style.error(&[&reason])?;
                return Ok(FAILURE);
            }
            style.success(&["The message was accepted."])?;
            return Ok(SUCCESS);
        }
        let Some(counts) = reminders.run().map_err(ConsoleError::Thrown)? else {
            output.writeln("Another run is still at work.")?;
            return Ok(SUCCESS);
        };
        let hint = if counts.failed > 0 {
            " The reason is in Kimai's log."
        } else {
            ""
        };
        output.writeln(&format!(
            "Sent: {}. Not sent: {}.{hint}",
            counts.sent, counts.failed
        ))?;
        Ok(if counts.failed > 0 { FAILURE } else { SUCCESS })
    }
}
