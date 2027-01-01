//! `Domain/ApiError.php`.

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::value::{Thrown, php_array};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use crate::api::json;
use crate::domain::rules::INVALID_RULES;

const BAD_REQUEST: i64 = 400;
const FORBIDDEN: i64 = 403;
const NOT_FOUND: i64 = 404;
pub(crate) const CONFLICT: i64 = 409;
pub(crate) const UNAVAILABLE: i64 = 503;

/// Why a client gets no data.
pub(crate) enum ApiError {
    /// The client gets this reason.
    Refused {
        status: i64,
        code: String,
        message: String,
    },
    /// An error of the program.
    Thrown(Throwable),
}

impl From<Throwable> for ApiError {
    fn from(error: Throwable) -> Self {
        Self::Thrown(error)
    }
}

impl From<Thrown> for ApiError {
    fn from(error: Thrown) -> Self {
        if error.class.as_bytes() == INVALID_RULES.as_bytes() {
            return Self::new(CONFLICT, "invalid_rules", error.message.to_string_lossy());
        }
        Self::Thrown(throwable(error))
    }
}

impl ApiError {
    fn new(status: i64, code: &str, message: impl Into<String>) -> Self {
        Self::Refused {
            status,
            code: code.to_owned(),
            message: message.into(),
        }
    }

    pub(crate) fn bad_request(code: &str, message: impl Into<String>) -> Self {
        Self::new(BAD_REQUEST, code, message)
    }

    pub(crate) fn not_found(code: &str, message: impl Into<String>) -> Self {
        Self::new(NOT_FOUND, code, message)
    }

    pub(crate) fn forbidden(message: &str) -> Self {
        Self::new(FORBIDDEN, "forbidden", message)
    }

    pub(crate) fn note_locked(message: &str) -> Self {
        Self::new(FORBIDDEN, "note_locked", message)
    }

    pub(crate) fn update_pending(message: &str) -> Self {
        Self::new(UNAVAILABLE, "update_pending", message)
    }

    /// The answer for the client.
    pub(crate) fn response(self) -> Result<Response, Throwable> {
        match self {
            Self::Refused {
                status,
                code,
                message,
            } => json(php_array!["error" => message, "code" => code], status),
            Self::Thrown(error) => Err(error),
        }
    }
}
