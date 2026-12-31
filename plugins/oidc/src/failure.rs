//! `Oidc/FlowException.php`: why a sign-in stops.

use std::fmt;

/// The reason. It goes only to the log, so it is always a fixed text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Failure(pub(crate) &'static str);

impl Failure {
    /// The settings or a token have JSON that is not valid.
    pub(crate) const JSON: Self = Self("Invalid JSON configuration or ID token.");
    /// The provider gives no usable answer.
    pub(crate) const PROVIDER: Self = Self("Provider HTTP request or response failed.");
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}
