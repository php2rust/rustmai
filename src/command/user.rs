//! The commands for the accounts: `src/Command/CreateUserCommand.php`,
//! `ActivateUserCommand.php`, `DeactivateUserCommand.php`,
//! `ChangePasswordCommand.php`, `ListUserCommand.php` and
//! `UserLoginLinkCommand.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::question_helper::QuestionHelper;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::question::question::Question;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_security_core::user::UserRef;
use symfony_security_http::login_link::login_link_handler::LoginLinkHandlerInterface as _;

use super::environment::Environment;
use super::information::cells;
use super::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, allow, argument, failure, flag, has_flag,
    require, text,
};
use crate::doctrine::entity::{read, read_text, write};
use crate::doctrine::mapping::USER;
use crate::security::login_link;
use crate::user::entity::{
    add_role, is_internal, mark_password_requested, mark_password_reset_link,
    set_requires_password_reset,
};
use crate::user::{ROLE_ADMIN, ROLE_USER, User, language_of, roles_of};
use crate::validator::SaveError;

/// How often a person can type a password.
const PASSWORD_ATTEMPTS: i64 = 3;

/// `askForPassword($input, $output)`.
fn ask_password(input: &Input, output: &mut dyn OutputInterface) -> Result<String> {
    let mut question = Question::new("Please enter the password: ", Value::Null);
    question
        .set_validator(Some(Arc::new(|value: Value| {
            let password = text(&value).unwrap_or_default();
            // PHP's `empty()` also refuses a zero.
            if ["", "0"].contains(&password.trim()) {
                let message = "The password may not be empty";
                return Err(ConsoleError::Thrown(Thrown::new("Exception", message, 0)));
            }
            Ok(value)
        })))
        .set_hidden(true)?
        .set_max_attempts(Some(PASSWORD_ATTEMPTS))?;
    let password = QuestionHelper::new().ask(input, output, &question)?;
    Ok(text(&password).unwrap_or_default())
}

/// The argument `password`, or what a person types.
fn password(input: &Input, output: &mut dyn OutputInterface) -> Result<String> {
    match text(&input.get_argument("password")?) {
        Some(password) => Ok(password),
        None => ask_password(input, output),
    }
}

/// The result of `saveUser()`.
type Stored = std::result::Result<(), SaveError>;

/// Tells about a result of `saveUser()`: `message`, or the broken rules.
fn report(io: &mut SymfonyStyle<'_>, result: Stored, message: &str) -> Result<i64> {
    match result {
        Ok(()) => {
            io.success(&[message])?;
            Ok(SUCCESS)
        }
        Err(SaveError::Invalid(violations)) => {
            for violation in violations.iter() {
                let message = violation.get_message().to_php_string();
                io.error(&[&format!(
                    "{}: {}",
                    violation.get_property_path(),
                    message.to_string_lossy()
                )])?;
            }
            Ok(FAILURE)
        }
        Err(SaveError::Other(thrown)) => Err(ConsoleError::Thrown(thrown)),
    }
}

/// `kimai:user:create`.
pub struct Create;

impl Create {
    /// The new user, which is not stored.
    fn user(environment: &Environment, input: &Input, password: &str) -> Result<Object> {
        let user = environment.user_service()?.create();
        let user = user.map_err(ConsoleError::Thrown)?;
        let roles = Some(argument(input, "role")?).filter(|role| !["", "0"].contains(&&**role));
        let roles = roles.unwrap_or_else(|| ROLE_USER.to_owned());
        let needs_reset = has_flag(input, "request-password")?;
        let name = argument(input, "username")?;
        let email = argument(input, "email")?;
        let fill = || {
            write(&user, "username", Value::from(name.as_str()))?;
            write(&user, "plainPassword", Value::from(password))?;
            write(&user, "email", Value::from(email.as_str()))?;
            roles
                .split(',')
                .try_for_each(|role| add_role(&user, role))?;
            if needs_reset {
                set_requires_password_reset(&user, true)?;
            }
            Ok(())
        };
        fill().map_err(ConsoleError::Thrown)?;
        Ok(user)
    }
}

impl ConsoleCommand for Create {
    fn definition(&self) -> Definition {
        Definition::new("kimai:user:create", "Create a new user")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help("This command allows you to create a new user.");
        require(
            command,
            "username",
            "A name for the new user (must be unique)",
        )?;
        require(
            command,
            "email",
            "Email address of the new user (must be unique)",
        )?;
        let roles =
            format!("A comma separated list of user roles, e.g. \"{ROLE_USER},{ROLE_ADMIN}\"");
        allow(command, "role", &roles, Value::from(ROLE_USER))?;
        allow(
            command,
            "password",
            "Password for the new user (requested if not provided)",
            Value::Null,
        )?;
        flag(
            command,
            "request-password",
            "The user needs to set a new password during next login",
        )?;
        flag(
            command,
            "ignore-existing",
            "Exit successfully instead of failing if the username or email is already in use",
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let name = argument(input, "username")?;
        if has_flag(input, "ignore-existing")?
            && (environment.find_user(&name)?.is_some()
                || environment.find_user(&argument(input, "email")?)?.is_some())
        {
            let message = format!("User \"{name}\" already exists, skipping creation.");
            SymfonyStyle::new(input, output)?.note(&[&message])?;
            return Ok(SUCCESS);
        }
        let password = password(input, output)?;
        let user = Self::user(&environment, input, &password)?;
        let result = environment.user_service()?.save(&user);
        let mut io = SymfonyStyle::new(input, output)?;
        report(&mut io, result, &format!("Success! Created user: {name}"))
    }
}

/// `kimai:user:activate` with `true`, and `kimai:user:deactivate` with
/// `false`.
pub struct SetEnabled(pub bool);

impl ConsoleCommand for SetEnabled {
    fn definition(&self) -> Definition {
        if self.0 {
            Definition::new("kimai:user:activate", "Activate a user")
        } else {
            Definition::new("kimai:user:deactivate", "Deactivate a user")
        }
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        require(command, "username", "The username")?;
        command.set_help(if self.0 {
            include_str!("help/activate.txt")
        } else {
            include_str!("help/deactivate.txt")
        });
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let name = argument(input, "username")?;
        let environment = Environment::new()?;
        let user = environment.user(&name)?;
        let enabled = read(&user, "enabled").map_err(ConsoleError::Thrown)?;
        let mut io = SymfonyStyle::new(input, output)?;
        if enabled.is_truthy() == self.0 {
            let state = if self.0 { "active" } else { "deactivated" };
            io.warning(&[&format!("User \"{name}\" is already {state}.")])?;
            return Ok(SUCCESS);
        }
        write(&user, "enabled", Value::Bool(self.0)).map_err(ConsoleError::Thrown)?;
        environment.save_user(&user)?;
        let change = if self.0 { "activated" } else { "deactivated" };
        io.success(&[&format!("User \"{name}\" has been {change}.")])?;
        Ok(SUCCESS)
    }
}

/// `kimai:user:password`.
pub struct SetPassword;

impl ConsoleCommand for SetPassword {
    fn definition(&self) -> Definition {
        Definition::new("kimai:user:password", "Change the password of a user")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        require(command, "username", "The username")?;
        allow(command, "password", "The password", Value::Null)?;
        command.set_help(include_str!("help/password.txt"));
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let name = argument(input, "username")?;
        let password = password(input, output)?;
        let environment = Environment::new()?;
        let user = environment.user(&name)?;
        write(&user, "plainPassword", Value::from(password)).map_err(ConsoleError::Thrown)?;
        let result = environment.user_service()?.update_password(&user);
        let mut io = SymfonyStyle::new(input, output)?;
        let message = format!("Changed password for user \"{name}\".");
        report(&mut io, result, &message)
    }
}

/// `kimai:user:list`.
pub struct List;

/// The columns of a user in the table.
fn columns(user: &Object) -> std::result::Result<[String; 5], Thrown> {
    let is_enabled = read(user, "enabled")?.is_truthy();
    Ok([
        read_text(user, "username")?,
        read_text(user, "email")?,
        roles_of(user)?.join(", "),
        if is_enabled { "Yes" } else { "-" }.to_owned(),
        read_text(user, "auth")?,
    ])
}

impl ConsoleCommand for List {
    fn definition(&self) -> Definition {
        Definition::new("kimai:user:list", "List all users")
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let repository = environment.manager()?.get_repository(USER);
        let users = repository.and_then(|repository| run_now(repository.find_all()));
        let users = users.map_err(ConsoleError::Thrown)?;
        let mut rows = Vec::new();
        for user in &users {
            rows.push(cells(columns(user).map_err(ConsoleError::Thrown)?));
        }
        let header = ["Username", "Email", "Roles", "Active", "Authenticator"];
        SymfonyStyle::new(input, output)?.table(header.map(Cell::from).into(), rows)?;
        Ok(SUCCESS)
    }
}

/// `kimai:user:login-link`.
pub struct LoginLink;

impl LoginLink {
    /// The user of the link, or why there is no link.
    fn user(
        environment: &Environment,
        input: &Input,
    ) -> Result<std::result::Result<Object, &'static str>> {
        let email = argument(input, "email")?;
        if email.is_empty() {
            return Ok(Err("Need email to create login URL"));
        }
        let repository = environment.manager()?.get_repository(USER);
        let user = repository.and_then(|repository| {
            run_now(repository.find_one_by(&php_array!["email" => email], None))
        });
        let Some(user) = user.map_err(ConsoleError::Thrown)? else {
            return Ok(Err("Need username to create login URL"));
        };
        if !read(&user, "enabled")
            .map_err(ConsoleError::Thrown)?
            .is_truthy()
        {
            return Ok(Err("User is not enabled"));
        }
        let is_internal = is_internal(&user).map_err(ConsoleError::Thrown)?;
        if !is_internal && !has_flag(input, "all-auth")? {
            return Ok(Err("User does not use internal login"));
        }
        Ok(Ok(user))
    }

    /// The link with the host of `DEFAULT_URI`.
    fn link(environment: &Environment, user: &Object) -> Result<String> {
        let services = &environment.services;
        let language = language_of(user).map_err(ConsoleError::Thrown)?;
        services.router.context().with_mut(|context| {
            context.set_parameter(b"_locale", Value::from(language));
        });
        let owner: UserRef = Arc::new(User::from_entity(user).map_err(ConsoleError::Thrown)?);
        let link = login_link::handler(services)
            .map_err(failure)?
            .create_login_link(&owner, None, None, &php_array![])
            .map_err(|error| ConsoleError::Runtime(error.to_string()))?;
        Ok(link.get_url().to_owned())
    }
}

/// The path and the query of an address.
fn without_host(link: &str) -> &str {
    let start = link.find("://").map_or(0, |position| position + 3);
    let path = link[start..].find('/').map(|position| start + position);
    path.map_or("/", |position| &link[position..])
}

impl ConsoleCommand for LoginLink {
    fn definition(&self) -> Definition {
        Definition {
            is_hidden: true,
            ..Definition::new(
                "kimai:user:login-link",
                "Create a URL that can be used to login as that user",
            )
        }
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        require(command, "email", "The email of the user")?;
        flag(
            command,
            "password-reset",
            "Whether the user needs to reset the password afterwards",
        )?;
        flag(
            command,
            "all-auth",
            "Ignore that the user is using an external authentication system",
        )?;
        flag(
            command,
            "absolute",
            "Generate an absolute URL including scheme and host (configured via DEFAULT_URI)",
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let user = match Self::user(&environment, input)? {
            Ok(user) => user,
            Err(message) => {
                SymfonyStyle::new(input, output)?.error(&[message])?;
                return Ok(FAILURE);
            }
        };
        let link = Self::link(&environment, &user)?;
        // Only this link asks for a new password.
        if has_flag(input, "password-reset")? {
            mark_password_requested(&user)
                .and_then(|()| mark_password_reset_link(&user, &link))
                .and_then(|()| environment.services.database.store(&user))
                .map_err(ConsoleError::Thrown)?;
        }
        let link = if has_flag(input, "absolute")? {
            &link
        } else {
            without_host(&link)
        };
        output.writeln(link)?;
        Ok(SUCCESS)
    }
}
