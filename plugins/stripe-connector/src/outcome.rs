//! `Common/Result/OperatorResult.php`, and the exceptions of the plugin, which
//! all have such a result and a text.

use std::fmt;

/// What the plugin tells the person who starts a command. Later ones are
/// worse: the exit code of a command is that of the worst one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Outcome {
    Success,
    NoChange,
    Retryable,
    ConfigurationError,
    Conflict,
    ManualReviewRequired,
    InternalError,
}

impl Outcome {
    /// The exit code of a command.
    pub(crate) const fn code(self) -> i64 {
        match self {
            Self::Success | Self::NoChange => 0,
            Self::Retryable => 10,
            Self::ConfigurationError => 20,
            Self::Conflict => 30,
            Self::ManualReviewRequired => 40,
            Self::InternalError => 50,
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Success => "SUCCESS",
            Self::NoChange => "NO_CHANGE",
            Self::Retryable => "RETRYABLE",
            Self::ConfigurationError => "CONFIGURATION_ERROR",
            Self::Conflict => "CONFLICT",
            Self::ManualReviewRequired => "MANUAL_REVIEW_REQUIRED",
            Self::InternalError => "INTERNAL_ERROR",
        })
    }
}

/// A result with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) outcome: Outcome,
    pub(crate) reason: String,
}

impl Report {
    pub(crate) fn new(outcome: Outcome, reason: impl Into<String>) -> Self {
        Self {
            outcome,
            reason: reason.into(),
        }
    }

    pub(crate) fn review(reason: impl Into<String>) -> Self {
        Self::new(Outcome::ManualReviewRequired, reason)
    }
}
