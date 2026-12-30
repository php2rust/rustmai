//! The JSON answers of the API: the configuration of `FOSRestBundle` and of
//! the JMS serializer (`config/packages/fos_rest.yaml`,
//! `config/packages/jms_serializer.yaml`).

pub mod entity;
pub mod error;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::json::{
    EncodeFailure, JSON_PRESERVE_ZERO_FRACTION, JSON_UNESCAPED_SLASHES, encode,
};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use crate::error::{message, throwable};

/// The content type of all answers.
pub const CONTENT_TYPE: &str = "application/json";
/// The levels that `json_encode()` goes down.
const DEPTH: usize = 512;

/// The rule `^/api` of the format listener: these addresses answer with JSON,
/// also when there is an error.
///
/// # Errors
///
/// The address of the request is not valid.
pub fn is_api_path(request: &mut Request) -> Result<bool, Throwable> {
    let path = request.get_path_info().map_err(throwable)?;
    Ok(path.as_bytes().starts_with(b"/api"))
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

/// `new View(null, 204)` as a response.
///
/// # Errors
///
/// The response is not valid.
pub fn no_content() -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(Some(""), 204, headers).map_err(throwable)
}
