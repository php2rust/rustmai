//! The JSON answers of the API: the configuration of `FOSRestBundle` and of
//! the JMS serializer (`config/packages/fos_rest.yaml`,
//! `config/packages/jms_serializer.yaml`).

pub mod details;
pub mod entity;
pub mod error;
pub mod parameters;

use php2rs_compatibility_tools::value::json::{
    EncodeFailure, JSON_PRESERVE_ZERO_FRACTION, JSON_UNESCAPED_SLASHES, encode,
};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_error_iterator::ErrorItem;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface;

use crate::error::{message, throwable};
use crate::pagination::Pagination;

/// The content type of all answers.
pub const CONTENT_TYPE: &str = "application/json";
/// `failed_validation`: the status of an answer with the errors of a form.
const FAILED_VALIDATION: i64 = 400;
/// The levels that `json_encode()` goes down.
const DEPTH: usize = 512;

/// `FOSRestBundle::ZONE_ATTRIBUTE`: a request with `false` here has an address
/// of the API, but the listeners of the API leave it alone.
pub const ZONE_ATTRIBUTE: &str = "_fos_rest_zone";

/// The rule `^/api` of the format listener: these addresses answer with JSON,
/// also when there is an error.
///
/// # Errors
///
/// The address of the request is not valid.
pub fn is_api_path(request: &mut Request) -> Result<bool, Throwable> {
    let zone = request.attributes().get(ZONE_ATTRIBUTE, Value::Null);
    let path = request.get_path_info().map_err(throwable)?;
    Ok(!matches!(zone, Value::Bool(false)) && path.as_bytes().starts_with(b"/api"))
}

/// The text of a value, as the serializer writes it.
///
/// # Errors
///
/// The value has a text that is not UTF-8.
pub fn to_json(value: &Value) -> Result<String, Throwable> {
    let flags = JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION;
    let encoded = encode(value, flags, DEPTH).map_err(|failure| match failure {
        EncodeFailure::Thrown(thrown) => throwable(thrown),
        EncodeFailure::Json { error, .. } => message(error.message()),
    })?;
    match encoded.error {
        Some(error) => Err(message(error.message())),
        None => Ok(encoded.json.unwrap_or_default()),
    }
}

/// `new View($value, 200)` as a response.
///
/// # Errors
///
/// See [`to_json`].
pub fn response(value: &Value) -> Result<Response, Throwable> {
    response_with(value, 200)
}

/// `new View($value, $status)` as a response.
///
/// # Errors
///
/// See [`to_json`].
pub fn response_with(value: &Value, status: i64) -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new([("Content-Type", CONTENT_TYPE)]).map_err(throwable)?;
    Response::new(Some(to_json(value)?), status, headers).map_err(throwable)
}

/// The headers of a list with pages (`ViewHandler::handle()`).
///
/// # Errors
///
/// A header is not valid.
pub fn add_pages(response: &mut Response, pagination: &Pagination) -> Result<(), Throwable> {
    for (name, number) in [
        ("X-Page", pagination.page),
        ("X-Total-Count", pagination.total),
        ("X-Total-Pages", pagination.pages()),
        ("X-Per-Page", pagination.size),
    ] {
        let headers = response.headers_mut();
        let result = headers.set(name.as_bytes(), number.to_string().as_str(), true);
        result.map_err(throwable)?;
    }
    Ok(())
}

/// `new View($form)` for a form with errors: the texts of the errors in the
/// language of the user (`FormErrorHandler`).
///
/// # Errors
///
/// A text cannot be translated.
pub fn form_errors(
    form: &FormRef,
    translator: &dyn TranslatorInterface,
) -> Result<Response, Throwable> {
    let errors = errors_of(form, translator)?;
    let answer = php_array![
        "code" => FAILED_VALIDATION,
        "message" => "Validation Failed",
        "errors" => errors,
    ];
    response_with(&Value::Array(answer), FAILED_VALIDATION)
}

/// `convertFormToArray($form)`: the errors of a form and of its fields.
fn errors_of(form: &FormRef, translator: &dyn TranslatorInterface) -> Result<Value, Throwable> {
    let mut texts = Vec::new();
    let errors = form.get_errors(false, true).map_err(throwable)?;
    for error in errors.iter().filter_map(ErrorItem::error) {
        let mut parameters = PhpArray::new();
        if let Some(plural) = error.get_message_pluralization() {
            parameters.insert("%count%", Value::Int(plural));
        }
        for (name, value) in error.get_message_parameters().iter() {
            if !parameters.contains_key(name) {
                parameters.insert(name.clone(), value.clone());
            }
        }
        let template = error.get_message_template().as_bytes();
        let text = translator.trans(Some(template), &parameters, Some("validators"), None);
        texts.push(Value::String(text.map_err(throwable)?));
    }
    let mut fields = PhpArray::new();
    for (name, field) in form.all() {
        fields.insert(name.as_str(), errors_of(&field, translator)?);
    }
    let mut answer = PhpArray::new();
    if !texts.is_empty() {
        answer.insert("errors", Value::Array(PhpArray::list(texts)));
    }
    if !fields.is_empty() {
        answer.insert("children", Value::Array(fields));
    }
    Ok(StdClass::object(answer))
}

/// `new View(null, 204)` as a response.
///
/// # Errors
///
/// The response is not valid.
pub fn no_content() -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(Some(""), 204, headers).map_err(throwable)
}
