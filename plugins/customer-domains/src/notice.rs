//! `Domain/Notice.php`: the mail about the dates.

use kimai_rs::doctrine::entity::text;
use kimai_rs::locales;
use kimai_rs::mail::exception;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_mime::Email;
use symfony_mime::part::Body;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::days;
use crate::watch::{Line, Watch};

/// The setting with the addresses.
pub(crate) const EMAIL: &str = "customer_domains.email";

/// `recipients()`: the addresses in the settings.
pub(crate) fn recipients(services: &Services) -> Vec<String> {
    let written = text(&services.configuration.find(EMAIL)).unwrap_or_default();
    let addresses = written.split(|c: char| c.is_ascii_whitespace() || c == ',' || c == ';');
    let is_valid = |address: &&str| {
        let result = filter_var(
            &Value::from(*address),
            FILTER_VALIDATE_EMAIL,
            &Value::Int(0),
        );
        result.is_ok_and(|address| address.is_truthy())
    };
    addresses.filter(is_valid).map(str::to_owned).collect()
}

/// The texts of the mail in one language.
struct Texts(RequestTranslator);

impl Texts {
    fn get(&self, name: &str, values: &PhpArray) -> Result<String, Thrown> {
        let key = format!("customer_domains.mail.{name}");
        let text = self.0.trans(Some(key.as_bytes()), values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// `sentence($what, $name, $expires, $language)`.
    fn sentence(&self, line: &Line) -> Result<String, Thrown> {
        let left = days::left(line.expires);
        let end = if left < 0 { "_over" } else { "" };
        let date = DateTimeImmutable::now().set_timestamp(line.expires);
        let utc = php2rs_compatibility_tools::date::DateTimeZone::utc();
        let values = php_array![
            "%name%" => line.name.as_str(),
            "%date%" => date.set_timezone(&utc).format("Y-m-d"),
            "%days%" => left.abs(),
        ];
        self.get(&format!("{}{end}", line.what.name()), &values)
    }
}

/// `send($customers)`: how many dates the mail had, 0 when none was sent.
pub(crate) fn send(
    services: &Services,
    watch: &Watch<'_>,
    customers: &[Object],
) -> Result<usize, Thrown> {
    let recipients = recipients(services);
    if recipients.is_empty() {
        return Ok(0);
    }
    let lines = watch.to_tell(customers)?;
    let Some((_, first)) = lines.first() else {
        return Ok(0);
    };
    let count = lines.len();
    let language = text(&services.configuration.find("defaults.user.language"));
    let language = language.unwrap_or_else(|| locales::DEFAULT.to_owned());
    let texts = Texts(RequestTranslator::new(language.clone()));
    let none = PhpArray::new();
    let mut body = vec![texts.get("intro", &none)?, String::new()];
    for (_, line) in &lines {
        body.push(format!("- {}", texts.sentence(line)?));
        body.push(format!("  {}", line.customers.join(", ")));
    }
    body.extend([String::new(), texts.get("advice", &none)?]);
    let mut subject = texts.sentence(first)?;
    if count > 1 {
        subject = format!("{subject} (+{})", count - 1);
    }
    let body = Body::String(format!("{}\n", body.join("\n")).into_bytes());
    let mut message = Email::new(None, None);
    message
        .to(recipients.iter().map(String::as_str))
        .and_then(|message| message.subject(&subject))
        .and_then(|message| message.text(Some(body), "utf-8"))
        .map_err(exception)?;
    services.notifications.mailer().send(message, &language)?;
    // Only after it was sent: when the mail server refuses it, tomorrow's run
    // tries again.
    watch.told(lines)?;
    Ok(count)
}
