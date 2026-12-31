//! `src/Command/MailTestCommand.php`.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_console::command::command::Command;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_mime::Email;

use super::environment::Environment;
use super::{
    ConsoleCommand, Definition, Result, SUCCESS, Stop, argument, invalid, option, require,
};
use crate::doctrine::entity::write;
use crate::doctrine::mapping::USER;
use crate::mail::notification::{Change, SecurityNotificationMailer};
use crate::mail::{address_to, exception};
use crate::user::entity::set_preference;
use crate::{access_token, constants, locales};

/// `TEMPLATES`.
const TEMPLATES: [&str; 8] = [
    "email_changed",
    "username_changed",
    "password_changed",
    "totp_enabled",
    "totp_disabled",
    "access_token_created",
    "access_token_deleted",
    "password_forgotten",
];

/// The link in the test mail about a forgotten password.
const LINK: &str = "https://www.example.com/auth/link/check?user=test_user&expires=0&hash=test";

/// `sendTestEmail($to)`.
fn send_plain(mailer: &SecurityNotificationMailer, to: &str) -> std::result::Result<(), Thrown> {
    let mut message = Email::default();
    address_to(&mut message, to)?;
    message
        .subject(format!("Test email - {}", constants::SOFTWARE))
        .and_then(|message| {
            message.text(
                Some("This is a test email from your time-tracker".into()),
                "utf-8",
            )
        })
        .map_err(exception)?;
    mailer.mailer().send(message, locales::DEFAULT)
}

/// `createTestUser($email, $language)`.
fn test_user(email: &str, language: &str) -> std::result::Result<Object, Thrown> {
    let user = construct(USER, &[])?;
    set_preference(&user, "language", Some(language))?;
    write(&user, "username", Value::from("test_user"))?;
    write(&user, "alias", Value::from("Test User"))?;
    write(&user, "email", Value::from(email))?;
    write(&user, "enabled", Value::Bool(true))?;
    Ok(user)
}

/// `createTestAccessToken($user)`.
fn test_token(user: &Object) -> std::result::Result<Object, Thrown> {
    let token = access_token::new(user)?;
    write(&token, "name", Value::from("Test API token"))?;
    Ok(token)
}

/// `sendTemplate($template, $to, $language)`.
fn send_template(
    mailer: &SecurityNotificationMailer,
    template: &str,
    to: &str,
    language: &str,
) -> std::result::Result<(), Thrown> {
    let user = test_user(to, language)?;
    let change = match template {
        // The old address is not a real one, so it gets no mail.
        "email_changed" => return mailer.send_email_changed(&user, "previous@example.com", to),
        "password_forgotten" => return mailer.send_password_reset(&user, LINK),
        "username_changed" => Change::Username(user, "previous_user".to_owned()),
        "password_changed" => Change::Password(user),
        "totp_enabled" => Change::TotpEnabled(user),
        "totp_disabled" => Change::TotpDisabled(user),
        "access_token_created" => Change::TokenCreated(test_token(&user)?),
        _ => Change::TokenDeleted(test_token(&user)?),
    };
    mailer.send(&change)
}

/// `kimai:mail:test`.
pub struct Test;

impl Test {
    /// Sends the mail, and gives the message about it.
    fn send(input: &Input) -> std::result::Result<Option<String>, Stop> {
        let to = argument(input, "to")?;
        if to.is_empty() {
            return Err(invalid("Need a non-empty \"to\" address").into());
        }
        let language = option(input, "language")?;
        let Some(template) = option(input, "template")? else {
            if language.is_some() {
                let message = "The \"--language\" option can only be used together with \
                               \"--template\"";
                return Err(message.into());
            }
            send_plain(&Environment::new()?.services.notifications, &to)?;
            return Ok(None);
        };
        if !TEMPLATES.contains(&template.as_str()) {
            let known = TEMPLATES.join(", ");
            let message = format!("Unknown template \"{template}\", allowed are: {known}");
            return Err(Stop::Refused(message));
        }
        let language = language.unwrap_or_else(|| locales::DEFAULT.to_owned());
        let languages = locales::translated();
        if !languages.contains(&language.as_str()) {
            let known = languages.join(", ");
            let message = format!("Unknown language \"{language}\", allowed are: {known}");
            return Err(Stop::Refused(message));
        }
        let environment = Environment::new()?;
        send_template(
            &environment.services.notifications,
            &template,
            &to,
            &language,
        )?;
        Ok(Some(format!(
            "Sent template \"{template}\" in language \"{language}\" to {to}"
        )))
    }
}

impl ConsoleCommand for Test {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:mail:test",
            "Send a test email using MAILER_URL and MAILER_FROM",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        require(command, "to", "The email address to send the email to")?;
        let known = TEMPLATES.join(", ");
        command.add_option(
            "template",
            Shortcut::None,
            Some(VALUE_REQUIRED),
            &format!("Send a specific email template with test data, one of: {known}"),
            Value::Null,
            SuggestedValues::list(TEMPLATES),
        )?;
        command.add_option(
            "language",
            Shortcut::None,
            Some(VALUE_REQUIRED),
            &format!(
                "The language of the email template, e.g. \"de\" (default: \"{}\")",
                locales::DEFAULT
            ),
            Value::Null,
            SuggestedValues::list(locales::translated().iter().copied()),
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        match Self::send(input) {
            Ok(Some(message)) => SymfonyStyle::new(input, output)?.success(&[&message])?,
            Ok(None) => {}
            Err(stop) => return stop.report(input, output),
        }
        Ok(SUCCESS)
    }
}
