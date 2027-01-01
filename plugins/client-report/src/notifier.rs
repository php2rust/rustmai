//! `Report/ShareNotifier.php`: a mail to the person who made a link, when the
//! client opens it for the first time.

use kimai_rs::doctrine::entity::{read, related, text};
use kimai_rs::mail::invalid;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::language_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, php_array};
use symfony_mime::Email;
use symfony_mime::part::Body;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::DOMAIN;
use crate::entity::{customer_name, date, scope_name};

/// `notifyFirstView($report, $url)`. A mail server that does not work is no
/// error for the client.
pub(crate) fn notify(services: &Services, report: &Object, url: &str) -> Result<(), Thrown> {
    let Some(creator) = related(report, "createdBy")? else {
        return Ok(());
    };
    if text(&read(&creator, "email")?).is_none() || !read(&creator, "enabled")?.is_truthy() {
        return Ok(());
    }
    let language = language_of(&creator)?;
    let message = message(report, url, &language)?;
    let mailer = services.notifications.mailer();
    if let Err(error) = mailer.send_to_user(&creator, message, &language) {
        tracing::error!("client_report: the mail about the first view failed: {error}");
    }
    Ok(())
}

fn message(report: &Object, url: &str, language: &str) -> Result<Email, Thrown> {
    let translator = RequestTranslator::new(language.to_owned());
    let translate = |key: &str, values: &PhpArray| -> Result<String, Thrown> {
        let text = translator.trans(Some(key.as_bytes()), values, Some(DOMAIN), None)?;
        Ok(text.to_string_lossy().into_owned())
    };
    let none = PhpArray::new();
    let scope = format!("{} - {}", customer_name(report)?, scope_name(report)?);
    let scope = scope.trim_matches([' ', '-']);
    let day = |property| -> Result<String, Thrown> {
        let day = date(report, property)?.map(|day| day.format("d.m.Y"));
        Ok(day.unwrap_or_else(|| "?".to_owned()))
    };
    let period = format!("{} - {}", day("dateStart")?, day("dateEnd")?);
    let line = |key, value: &str| Ok(format!("{}: {value}", translate(key, &none)?));
    let lines: [Result<String, Thrown>; 7] = [
        translate("mail.intro", &none),
        Ok(String::new()),
        line("mail.scope", scope),
        line("mail.period", &period),
        line("mail.link", url),
        Ok(String::new()),
        translate("mail.footer", &none),
    ];
    let lines: Vec<_> = lines.into_iter().collect::<Result<_, _>>()?;
    let values = php_array!["%scope%" => scope, "%period%" => period.as_str()];
    let subject = translate("mail.subject", &values)?;
    let body = Body::String(lines.join("\n").into_bytes());
    let mut message = Email::new(None, None);
    message
        .subject(&subject)
        .and_then(|message| message.text(Some(body), "utf-8"))
        .map_err(invalid)?;
    Ok(message)
}
