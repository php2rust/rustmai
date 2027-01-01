//! The errors of the API: `FlattenExceptionHandler` of `FOSRestBundle`, and
//! `src/API/Serializer/ValidationFailedExceptionErrorHandler.php`.

use std::error::Error;
use std::{fmt, io};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use quick_xml::Writer;
use quick_xml::events::{BytesCData, BytesDecl, BytesText, Event};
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

/// The formats of `fos_rest` for an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Xml,
}

impl Format {
    /// The format for `getPreferredFormat()`, if it is one for data.
    pub fn from_name(name: &[u8]) -> Option<Self> {
        match name {
            b"json" => Some(Self::Json),
            b"xml" => Some(Self::Xml),
            _ => None,
        }
    }
}

/// `SerializerErrorRenderer` of `FOSRestBundle`, for one error.
pub struct DataErrorRenderer {
    /// The answer for a record that breaks a rule.
    violations: Option<Value>,
    format: Format,
}

impl DataErrorRenderer {
    /// The renderer for an error of a request, whose user has a language.
    ///
    /// # Errors
    ///
    /// A message cannot be translated.
    pub fn new(error: &Throwable, language: &str, format: Format) -> Result<Self, Throwable> {
        let failed = error.downcast_ref::<ValidationFailed>();
        let violations = failed.map(|failed| violations(failed, language));
        Ok(Self {
            violations: violations.transpose().map_err(throwable)?,
            format,
        })
    }
}

/// `XmlSerializationVisitor`: an error as XML.
fn to_xml(code: i64, message: &str) -> io::Result<String> {
    let mut writer = Writer::new_with_indent(Vec::new(), ' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    writer
        .create_element("result")
        .write_inner_content(|writer| {
            let code = code.to_string();
            let code = BytesText::new(&code);
            writer.create_element("code").write_text_content(code)?;
            let message = BytesCData::new(message);
            writer
                .create_element("message")
                .write_cdata_content(message)?;
            Ok(())
        })?;
    let mut text = writer.into_inner();
    text.push(b'\n');
    String::from_utf8(text).map_err(io::Error::other)
}

impl ErrorRendererInterface for DataErrorRenderer {
    fn render(&self, exception: &dyn ErrorThrowable) -> Result<FlattenException, RendererError> {
        let status = self.violations.is_some().then_some(400);
        let mut flat = FlattenException::create_from_throwable(exception, status, PhpArray::new());
        if flat.get_status_code() >= 500 {
            tracing::error!("{}", flat.get_message());
        }
        // `fos_rest.exception.messages`: a client reads there what replaces a
        // route that is gone.
        let message = if flat.get_status_code() == 410 {
            flat.get_message().to_string()
        } else {
            flat.get_status_text().to_string()
        };
        let (content_type, body) = match self.format {
            Format::Json => {
                let body = self.violations.clone().unwrap_or_else(|| {
                    Value::Array(php_array![
                        "code" => flat.get_status_code(),
                        "message" => message.as_str(),
                    ])
                });
                (
                    CONTENT_TYPE,
                    to_json(&body).map_err(|error| error.to_string()),
                )
            }
            Format::Xml => {
                let body = to_xml(flat.get_status_code(), &message);
                ("text/xml", body.map_err(|error| error.to_string()))
            }
        };
        let body = body.unwrap_or_else(|error| {
            tracing::error!(%error, "the error has no text");
            String::new()
        });
        let mut headers = flat.get_headers().clone();
        for (name, value) in [("Content-Type", content_type), ("Vary", "Accept")] {
            if !headers.contains_key(&Key::from(name)) {
                headers.insert(name, Value::from(value));
            }
        }
        flat.set_headers(headers);
        flat.set_as_string(Some(PhpString::from(body)));
        Ok(flat)
    }
}
