//! `Command/UpdateUsersFromSamlLogCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, option, value};
use kimai_rs::doctrine::entity::{read, read_text};
use php2rs_compatibility_tools::value::{Key, Object, Thrown, Value};
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::claims::{Claims, MANAGER_EMAIL};
use crate::hydrate::Hydrator;
use crate::log::{latest, latest_of_all};

const USER: &str = "user";

/// `kimai:bundle:aak-saml:update-from-log`.
pub(crate) struct Update;

/// `updateUserFromClaims($user, $claimsLog)`.
fn update(
    hydrator: &Hydrator<'_>,
    user: Option<&Object>,
    log: Option<&Object>,
) -> std::result::Result<(), Thrown> {
    let (Some(user), Some(log)) = (user, log) else {
        return Ok(());
    };
    match read(log, "claims")? {
        Value::Array(claims)
            if claims
                .get(&Key::from(MANAGER_EMAIL))
                .is_some_and(|claim| !claim.is_null()) =>
        {
            hydrator.hydrate(user, &Claims::new(&claims)?)
        }
        _ => Ok(()),
    }
}

/// The users to change, with their logs. The last part of an item is an error
/// that stops the command.
fn run(
    hydrator: &Hydrator<'_>,
    email: Option<&str>,
    mut advance: impl FnMut() -> Result<()>,
) -> Result<std::result::Result<(), Thrown>> {
    let database = hydrator.database;
    if let Some(email) = email {
        let updated = hydrator.find_user(email).and_then(|user| {
            let Some(user) = user else {
                return Ok(false);
            };
            let log = latest(database, &read_text(&user, "username")?, true)?;
            update(hydrator, Some(&user), log.as_ref()).map(|()| true)
        });
        return match updated {
            Ok(true) => advance().map(Ok),
            Ok(false) => Ok(Ok(())),
            Err(error) => Ok(Err(error)),
        };
    }
    let logs = match latest_of_all(database) {
        Ok(logs) => logs,
        Err(error) => return Ok(Err(error)),
    };
    for log in logs {
        let updated = read_text(&log, "samlUserEmail")
            .and_then(|email| hydrator.find_user(&email))
            .and_then(|user| update(hydrator, user.as_ref(), Some(&log)));
        if let Err(error) = updated {
            return Ok(Err(error));
        }
        advance()?;
    }
    Ok(Ok(()))
}

impl ConsoleCommand for Update {
    fn definition(&self) -> Definition {
        Definition::new("kimai:bundle:aak-saml:update-from-log", "")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help("Updates and sets team associations from SAML log");
        value(command, USER, VALUE_REQUIRED, "").map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let environment = Environment::new()?;
        let hydrator = Hydrator {
            database: &environment.services.database,
            users: environment.user_service()?,
        };
        // The original makes a plain `ProgressBar`, without the characters of
        // the style.
        let mut progress = style.create_progress_bar(0, None)?;
        progress.set_bar_character("=");
        progress.set_empty_bar_character("-");
        progress.set_progress_character(">");
        progress.set_format("debug_nomax");
        progress.start(None, 0)?;
        style.flush_progress()?;
        let email = option(input, USER)?;
        let result = run(&hydrator, email.as_deref(), || {
            progress.advance(1)?;
            style.flush_progress()
        })?;
        if let Err(error) = result {
            let message = error.message.to_string_lossy();
            style.writeln(format!("<error>{message}</error>").as_str())?;
            return Ok(FAILURE);
        }
        progress.finish()?;
        style.flush_progress()?;
        Ok(SUCCESS)
    }
}
