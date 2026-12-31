//! The errors of `Mcp/ToolInvoker.php`: a tool that failed tells the agent
//! why, so that the agent can correct the call.

use kimai_rs::timesheet::service::Error;
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::Thrown;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::constraint_violation_list::ConstraintViolationList;

/// Why a tool has no result.
pub(crate) enum Failure {
    /// A text for the agent.
    Refused(String),
    /// An error that nobody expected.
    Broken(String),
}

impl Failure {
    /// `ResolutionException`, or `ToolResult::error($message)`.
    pub(crate) fn refused(message: impl Into<String>) -> Self {
        Self::Refused(message.into())
    }

    /// `ValidationFailedException`.
    fn invalid(violations: &ConstraintViolationList) -> Self {
        let texts = violations.iter().map(|violation| {
            let message = violation.get_message().to_php_string();
            let path = violation.get_property_path();
            format!("{path}: {}", message.to_string_lossy())
        });
        let texts = texts.collect::<Vec<_>>().join("; ");
        Self::Refused(format!("Kimai rejected this as invalid — {texts}"))
    }
}

impl From<Thrown> for Failure {
    fn from(thrown: Thrown) -> Self {
        Self::Broken(thrown.message.to_string_lossy().into_owned())
    }
}

impl From<Throwable> for Failure {
    fn from(error: Throwable) -> Self {
        Self::Broken(error.to_string())
    }
}

impl From<SaveError> for Failure {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Invalid(violations) => Self::invalid(&violations),
            SaveError::Other(thrown) => thrown.into(),
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(violations) | Error::CannotStop(violations) => {
                Self::invalid(&violations)
            }
            Error::Denied(message) => Self::Refused(format!("Permission denied — {message}")),
            Error::Other(thrown) => thrown.into(),
        }
    }
}
