//! `src/Command/PromoteUserCommand.php` and
//! `src/Command/DemoteUserCommand.php`.

use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::environment::Environment;
use super::{
    ConsoleCommand, Definition, Result, SUCCESS, allow, argument, flag, has_flag, invalid, require,
    text,
};
use crate::doctrine::entity::read_text;
use crate::user::entity::add_role;
use crate::user::{ROLE_SUPER_ADMIN, has_role, remove_role};

/// `kimai:user:promote` and `kimai:user:demote`.
#[derive(Clone, Copy)]
pub enum SetRole {
    Promote,
    Demote,
}

/// The message about a role, and if the user changed.
fn message(action: SetRole, username: &str, role: Option<&str>, is_change: bool) -> String {
    match (action, role, is_change) {
        (SetRole::Promote, None, true) => {
            format!("User \"{username}\" has been promoted as a super administrator.")
        }
        (SetRole::Promote, None, false) => {
            format!("User \"{username}\" does already have the super administrator role.")
        }
        (SetRole::Promote, Some(role), true) => {
            format!("Role \"{role}\" has been added to user \"{username}\".")
        }
        (SetRole::Promote, Some(role), false) => {
            format!("User \"{username}\" did already have \"{role}\" role.")
        }
        (SetRole::Demote, None, true) => {
            format!("Super administrator role has been removed from the user \"{username}\".")
        }
        (SetRole::Demote, None, false) => {
            format!("User \"{username}\" doesn't have the super administrator role.")
        }
        (SetRole::Demote, Some(role), true) => {
            format!("Role \"{role}\" has been removed from user \"{username}\".")
        }
        (SetRole::Demote, Some(role), false) => {
            format!("User \"{username}\" didn't have \"{role}\" role.")
        }
    }
}

impl ConsoleCommand for SetRole {
    fn definition(&self) -> Definition {
        match self {
            Self::Promote => {
                Definition::new("kimai:user:promote", "Promotes a user by adding a role")
            }
            Self::Demote => {
                Definition::new("kimai:user:demote", "Demote a user by removing a role")
            }
        }
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        require(command, "username", "The username")?;
        allow(command, "role", "The role", Value::Null)?;
        flag(
            command,
            "super",
            "Instead specifying role, use this to quickly add the super administrator role",
        )?;
        command.set_help(match self {
            Self::Promote => include_str!("help/promote.txt"),
            Self::Demote => include_str!("help/demote.txt"),
        });
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let role = text(&input.get_argument("role")?);
        let is_super = has_flag(input, "super")?;
        if role.is_some() && is_super {
            return Err(invalid(
                "You can pass either the role or the --super option (but not both \
                 simultaneously).",
            ));
        }
        if role.is_none() && !is_super {
            let message = "Not enough arguments, pass a role or use --super.";
            return Err(ConsoleError::Runtime(message.to_owned()));
        }
        let environment = Environment::new()?;
        let user = environment.user(&argument(input, "username")?)?;
        let username = read_text(&user, "username").map_err(ConsoleError::Thrown)?;
        let name = role.as_deref().unwrap_or(ROLE_SUPER_ADMIN);
        let knows_role = has_role(&user, name).map_err(ConsoleError::Thrown)?;
        let is_change = match self {
            Self::Promote => !knows_role,
            Self::Demote => knows_role,
        };
        if is_change {
            match self {
                Self::Promote => add_role(&user, name),
                Self::Demote => remove_role(&user, name),
            }
            .map_err(ConsoleError::Thrown)?;
            environment.save_user(&user)?;
        }
        let message = message(*self, &username, role.as_deref(), is_change);
        let mut io = SymfonyStyle::new(input, output)?;
        if is_change {
            io.success(&[&message])?;
        } else {
            io.warning(&[&message])?;
        }
        Ok(SUCCESS)
    }
}
