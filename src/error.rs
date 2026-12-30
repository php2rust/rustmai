//! Errors as the kernel carries them.

use std::error::Error;
use std::sync::Arc;

use symfony_http_kernel::exception::Throwable;

/// An error as a PHP throwable.
pub fn throwable(error: impl Error + Send + Sync + 'static) -> Throwable {
    Arc::new(error)
}

/// A `\RuntimeException` with a message.
pub fn message(message: impl Into<String>) -> Throwable {
    throwable(std::io::Error::other(message.into()))
}
