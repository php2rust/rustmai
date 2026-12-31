//! `Reminder/Sender.php`: sends a message with an approved template, through
//! Meta or through `ArabyBot`.

use std::env;

use kimai_rs::doctrine::entity::text;
use kimai_rs::http_client;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use serde_json::Value as Json;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;

use crate::memory::Outcome;
use crate::settings::{ARABYBOT, LANGUAGE, PHONE_NUMBER_ID, PROVIDER, TEMPLATE, TOKEN};

const META_ADDRESS: &str = "https://graph.facebook.com/v27.0";
const ARABYBOT_ADDRESS: &str = "https://app.arabybot.com/api/v1";
/// In seconds.
const TIMEOUT: i64 = 10;
/// The letters of a variable that `WhatsApp` takes.
const VARIABLE_LENGTH: usize = 500;
/// The letters of an error in the log.
const ERROR_LENGTH: usize = 300;

/// The sender with the settings of the installation.
pub(crate) struct Sender {
    is_arabybot: bool,
    token: String,
    phone_number_id: String,
    template: String,
    /// The language of the template, with its name at Meta.
    pub(crate) language: String,
}

/// The text in one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `WhatsApp` refuses a variable with a line break or a row of spaces, and an
/// empty one.
fn variable(text: &str) -> String {
    let text = one_line(text);
    if text.is_empty() {
        "-".to_owned()
    } else {
        text.chars().take(VARIABLE_LENGTH).collect()
    }
}

impl Sender {
    pub(crate) fn new(services: &Services) -> Self {
        let setting = |name| {
            let value = text(&services.configuration.find(name)).unwrap_or_default();
            value.trim().to_owned()
        };
        let or = |value: String, other: &dyn Fn() -> String| {
            if value.is_empty() { other() } else { value }
        };
        let token = env::var("WHATSAPP_REMINDERS_TOKEN").unwrap_or_default();
        Self {
            is_arabybot: setting(PROVIDER) == ARABYBOT,
            token: or(token.trim().to_owned(), &|| setting(TOKEN)),
            phone_number_id: setting(PHONE_NUMBER_ID),
            template: setting(TEMPLATE),
            language: or(setting(LANGUAGE), &|| "en".to_owned()),
        }
    }

    /// `missing()`: what the settings do not have.
    pub(crate) const fn missing(&self) -> Option<&'static str> {
        if self.token.is_empty() {
            Some("There is no access token in the settings.")
        } else if self.template.is_empty() {
            Some("There is no template name in the settings.")
        } else if !self.is_arabybot && self.phone_number_id.is_empty() {
            Some("There is no phone number ID in the settings.")
        } else {
            None
        }
    }

    const fn name(&self) -> &'static str {
        if self.is_arabybot { "ArabyBot" } else { "Meta" }
    }

    /// The address and the content of the request.
    fn message(&self, phone: &str, variables: &[String]) -> (String, PhpArray) {
        // Another address is only for tests.
        let test = env::var("WHATSAPP_REMINDERS_API").unwrap_or_default();
        let test = Some(test.trim_end_matches('/')).filter(|test| !test.is_empty());
        let (template, language) = (self.template.as_str(), self.language.as_str());
        if self.is_arabybot {
            let variables = variables.iter().map(|text| Value::from(text.as_str()));
            let body = php_array![
                "to" => phone,
                "template" => template,
                "language" => language,
                "variables" => PhpArray::list(variables),
            ];
            let address = test.unwrap_or(ARABYBOT_ADDRESS);
            return (format!("{address}/messages/template"), body);
        }
        let parameters = variables.iter().map(|text| {
            let parameter = php_array!["type" => "text", "text" => text.as_str()];
            Value::from(parameter)
        });
        let component = php_array!["type" => "body", "parameters" => PhpArray::list(parameters)];
        let body = php_array![
            "messaging_product" => "whatsapp",
            "to" => phone,
            "type" => "template",
            "template" => php_array![
                "name" => template,
                "language" => php_array!["code" => language],
                "components" => php_array![component],
            ],
        ];
        let id = self.phone_number_id.chars().filter(char::is_ascii_digit);
        let address = test.unwrap_or(META_ADDRESS);
        (
            format!("{address}/{}/messages", id.collect::<String>()),
            body,
        )
    }

    fn request(&self, address: &str, body: PhpArray) -> Result<(i64, Json), Exception> {
        let options = php_array![
            "auth_bearer" => self.token.as_str(),
            "json" => body,
            "timeout" => TIMEOUT,
            "max_duration" => TIMEOUT,
            "max_redirects" => 0,
        ];
        let answer = http_client::create()?.request("POST", address.as_bytes(), options)?;
        let status = answer.get_status_code()?;
        let content = answer.get_content(false)?;
        let content = serde_json::from_slice(content.as_bytes());
        Ok((status, content.unwrap_or_default()))
    }

    /// The error in an answer. Meta repeats the token in some errors.
    fn error_of(&self, answer: &Json) -> String {
        let error = if self.is_arabybot {
            ["message_en", "message", "error_code"]
                .map(|name| &answer[name])
                .into_iter()
                .find(|error| !error.is_null())
        } else {
            Some(&answer["error"]["message"])
        };
        let error = error.and_then(Json::as_str).unwrap_or_default();
        let error = one_line(&error.replace(&self.token, "…"));
        error.chars().take(ERROR_LENGTH).collect()
    }

    /// `send($phone, $variables)`: what happened, and the reason when the
    /// message did not arrive. The reason never has the token.
    pub(crate) fn send(&self, phone: &str, variables: [&str; 2]) -> (Outcome, String) {
        if let Some(missing) = self.missing() {
            return (Outcome::Refused, missing.to_owned());
        }
        let name = self.name();
        let (address, body) = self.message(phone, &variables.map(variable));
        match self.request(&address, body) {
            Err(_) => {
                let reason = "did not answer. The message is not sent again, because it may have \
                              arrived.";
                (Outcome::Unknown, format!("{name} {reason}"))
            }
            Ok((202, _)) => {
                let reason = "does not know whether the message arrived, so it is not sent again.";
                (Outcome::Unknown, format!("{name} {reason}"))
            }
            Ok((200..300, _)) => (Outcome::Sent, String::new()),
            Ok((status, answer)) => {
                let error = self.error_of(&answer);
                let reason = format!("{name} answered HTTP {status}. {error}");
                (Outcome::Refused, reason.trim_end().to_owned())
            }
        }
    }
}
