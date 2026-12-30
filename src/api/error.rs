//! The errors of the API: `FlattenExceptionHandler` of `FOSRestBundle`, and
//! `src/API/Serializer/ValidationFailedExceptionErrorHandler.php`.

use std::error::Error;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_error_handler::error_renderer::ErrorRendererInterface;
use symfony_error_handler::{
    Error as RendererError, FlattenException, Throwable as ErrorThrowable,
};
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface;
use symfony_validator::constraint_violation_list::ConstraintViolationList;

use super::{CONTENT_TYPE, to_json};
use crate::error::throwable;
use crate::twig::translator::RequestTranslator;

/// `ValidationFailedException`: a record breaks a rule.
#[derive(Debug)]
pub struct ValidationFailed {
    /// `getMessage()`.
    pub message: String,
    /// `getViolations()`.
    pub violations: ConstraintViolationList,
}

impl fmt::Display for ValidationFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for ValidationFailed {}

/// `serializeValidationExceptionToJson()`: the messages for each property, in
/// the language of the user.
fn violations(error: &ValidationFailed, language: &str) -> Result<Value, Thrown> {
    let translator = RequestTranslator::new(language.to_owned());
    let translate = |text: &[u8], parameters: &PhpArray| {
        translator
            .trans(Some(text), parameters, Some("validators"), None)
            .map(Value::String)
    };
    let mut children: Vec<(&str, Vec<Value>)> = Vec::new();
    for violation in error.violations.iter() {
        let mut parameters = PhpArray::new();
        if let Some(plural) = violation.get_plural() {
            parameters.insert("%count%", Value::Int(plural));
        }
        for (name, value) in violation.get_parameters().iter() {
            if !parameters.contains_key(name) {
                parameters.insert(name.clone(), value.clone());
            }
        }
        let text = translate(violation.get_message_template().as_bytes(), &parameters)?;
        let path = violation.get_property_path();
        match children.iter_mut().find(|(known, _)| *known == path) {
            Some((_, texts)) => texts.push(text),
            None => children.push((path, vec![text])),
        }
    }
    let children: PhpArray = children
        .into_iter()
        .map(|(path, texts)| {
            let texts = php_array!["errors" => PhpArray::list(texts)];
            (Key::from(path), Value::Array(texts))
        })
        .collect();
    Ok(Value::Array(php_array![
        "code" => "400",
        "message" => translate(error.message.as_bytes(), &PhpArray::new())?,
        "errors" => php_array!["children" => children],
    ]))
}

/// `SerializerErrorRenderer` of `FOSRestBundle`, for one error.
pub struct JsonErrorRenderer {
    /// The answer for a record that breaks a rule.
    violations: Option<Value>,
}

impl JsonErrorRenderer {
    /// The renderer for an error of a request, whose user has a language.
    ///
    /// # Errors
    ///
    /// A message cannot be translated.
    pub fn new(error: &Throwable, language: &str) -> Result<Self, Throwable> {
        let failed = error.downcast_ref::<ValidationFailed>();
        let violations = failed.map(|failed| violations(failed, language));
        Ok(Self {
            violations: violations.transpose().map_err(throwable)?,
        })
    }
}

impl ErrorRendererInterface for JsonErrorRenderer {
    fn render(&self, exception: &dyn ErrorThrowable) -> Result<FlattenException, RendererError> {
        let status = self.violations.is_some().then_some(400);
        let mut flat = FlattenException::create_from_throwable(exception, status, PhpArray::new());
        if flat.get_status_code() >= 500 {
            tracing::error!("{}", flat.get_message());
        }
        // `fos_rest.exception.messages`: a client reads there what replaces a
        // route that is gone.
        let message = if flat.get_status_code() == 410 {
            Value::from(flat.get_message().to_string())
        } else {
            Value::from(flat.get_status_text().clone())
        };
        let body = self.violations.clone().unwrap_or_else(|| {
            Value::Array(php_array![
                "code" => flat.get_status_code(),
                "message" => message,
            ])
        });
        let body = to_json(&body).unwrap_or_else(|error| {
            tracing::error!(%error, "the error has no JSON text");
            String::new()
        });
        let mut headers = flat.get_headers().clone();
        for (name, value) in [("Content-Type", CONTENT_TYPE), ("Vary", "Accept")] {
            if !headers.contains_key(&Key::from(name)) {
                headers.insert(name, Value::from(value));
            }
        }
        flat.set_headers(headers);
        flat.set_as_string(Some(PhpString::from(body)));
        Ok(flat)
    }
}
