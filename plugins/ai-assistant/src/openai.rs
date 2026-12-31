//! `Service/OpenAIService.php`.

use std::env;

use kimai_rs::mail::exception;
use kimai_rs::{constants, http_client};
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_client::contracts::HttpClientInterface as _;

const URL: &str = "https://api.openai.com/v1/chat/completions";
const URL_VARIABLE: &str = "AI_OPENAI_URL";
const MODEL: &str = "gpt-3.5-turbo";
const OK: i64 = 200;
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;

/// The value below some names, or null.
fn below<'a>(value: &'a Value, path: &[Key]) -> &'a Value {
    path.iter().fold(value, |value, key| match value {
        Value::Array(values) => values.get(key).unwrap_or(&Value::Null),
        _ => &Value::Null,
    })
}

/// The answer of the assistant.
pub(crate) struct Answer {
    pub content: String,
    pub usage: Value,
}

/// The API with a key.
pub(crate) struct OpenAi(pub String);

impl OpenAi {
    fn ask(
        &self,
        system: &str,
        message: &str,
        temperature: f64,
        tokens: i64,
    ) -> Result<Answer, Thrown> {
        let url = env::var(URL_VARIABLE).unwrap_or_else(|_| URL.to_owned());
        let options = php_array![
            "headers" => php_array![
                "Authorization" => format!("Bearer {}", self.0),
                "Content-Type" => "application/json",
            ],
            "json" => php_array![
                "model" => MODEL,
                "messages" => php_array![
                    php_array!["role" => "system", "content" => system],
                    php_array!["role" => "user", "content" => message],
                ],
                "temperature" => temperature,
                "max_tokens" => tokens,
            ],
        ];
        let client = http_client::create().map_err(exception)?;
        let response = client
            .request("POST", url.as_bytes(), options)
            .map_err(exception)?;
        let status = response.get_status_code().map_err(exception)?;
        let content = response.get_content(false).map_err(exception)?;
        let data = decode_assoc(&content, DEPTH, false).unwrap_or(Value::Null);
        if status != OK {
            let message = below(&data, &["error".into(), "message".into()]);
            let message = Some(message).filter(|message| !message.is_null());
            let message = message.and_then(Value::to_php_string).map_or_else(
                || "Unknown error".to_owned(),
                |message| message.to_string_lossy().into_owned(),
            );
            return Err(exception(format!("OpenAI API error: {message}")));
        }
        let path = [
            "choices".into(),
            0.into(),
            "message".into(),
            "content".into(),
        ];
        let content = below(&data, &path).to_php_string().unwrap_or_default();
        let usage = match below(&data, &["usage".into()]) {
            Value::Null => PhpArray::new().into(),
            usage => usage.clone(),
        };
        Ok(Answer {
            content: content.to_string_lossy().into_owned(),
            usage,
        })
    }

    /// `chat($message, $context)`.
    pub(crate) fn chat(&self, message: &str, user: &str, date: &str) -> Result<Answer, Thrown> {
        let prompt = include_str!("../prompts/chat.txt")
            .trim_end()
            .replace("{software}", constants::SOFTWARE)
            .replace("{current_date}", date)
            .replace("{user}", user);
        self.ask(&prompt, message, 0.7, 2000)
    }

    /// `parseTimelog($timelog)`. `date` is today, such as `2026-03-09`.
    pub(crate) fn parse(&self, log: &str, date: &str) -> Result<Value, Thrown> {
        let year = date.split('-').next().unwrap_or_default();
        let message = format!("Current date: {date} (Year: {year})\n\n{log}");
        let prompt = include_str!("../prompts/timelog.txt").trim_end();
        let answer = self.ask(prompt, &message, 0.1, 3000)?;
        decode_assoc(answer.content.as_bytes(), DEPTH, false).map_err(|error| {
            let reason = error.message();
            exception(format!("Failed to parse AI response as JSON: {reason}"))
        })
    }
}
