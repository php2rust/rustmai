//! What the services can refuse.

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::value::Thrown;
use symfony_http_kernel::exception::Throwable;

/// The reason why a service does not do its work.
#[derive(Debug)]
pub(crate) enum Problem {
    /// The key of a text in the domain `flashmessages`.
    Refused(&'static str),
    Failed(Thrown),
}

impl From<Thrown> for Problem {
    fn from(error: Thrown) -> Self {
        Self::Failed(error)
    }
}

impl Problem {
    /// The key of the text, or the error for the error page.
    pub(crate) fn key(self) -> Result<&'static str, Throwable> {
        match self {
            Self::Refused(key) => Ok(key),
            Self::Failed(error) => Err(throwable(error)),
        }
    }
}
