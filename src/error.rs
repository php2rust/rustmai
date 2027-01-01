//! Errors as the kernel carries them.

use std::error::Error;
use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use symfony_http_kernel::exception::Throwable;

/// An error as a PHP throwable.
pub fn throwable(error: impl Error + Send + Sync + 'static) -> Throwable {
    Arc::new(error)
}

/// A `\RuntimeException` with a message.
pub fn message(message: impl Into<String>) -> Throwable {
    throwable(std::io::Error::other(message.into()))
}

/// The exception of a service, for a method that reports only a [`Thrown`].
pub fn exception(error: &Throwable) -> Thrown {
    let thrown = error.downcast_ref::<Thrown>().cloned();
    thrown.unwrap_or_else(|| Thrown::new("RuntimeException", error.to_string(), 0))
}
