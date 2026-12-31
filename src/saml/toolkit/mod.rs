//! The parts of php-saml that Kimai uses: the messages of SAML 2.0 between
//! this program and an identity provider. `samael-crypto` checks and makes the
//! signatures and decrypts, and `uppsala` reads the XML.

pub mod encryption;
pub mod logout;
pub mod messages;
pub mod metadata;
pub mod response;
pub mod settings;
pub mod signature;
pub mod time;
pub mod url;
pub mod xml;

use std::fmt;

/// `Constants::NAMEID_UNSPECIFIED`.
pub const NAMEID_UNSPECIFIED: &str = "urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified";
/// `Constants::NAMEID_ENTITY`.
pub const NAMEID_ENTITY: &str = "urn:oasis:names:tc:SAML:2.0:nameid-format:entity";
/// `Constants::NAMEID_ENCRYPTED`.
pub const NAMEID_ENCRYPTED: &str = "urn:oasis:names:tc:SAML:2.0:nameid-format:encrypted";
/// `Constants::STATUS_SUCCESS`.
pub const STATUS_SUCCESS: &str = "urn:oasis:names:tc:SAML:2.0:status:Success";
/// `Constants::ALLOWED_CLOCK_DRIFT`, in seconds.
pub const CLOCK_DRIFT: i64 = 180;

/// `ValidationError` and `Error`: why a message or a setting is not valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SamlError(String);

impl SamlError {
    /// An error with this message.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// `getMessage()`.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SamlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SamlError {}

/// `empty($text)` of PHP.
pub fn is_empty(text: &str) -> bool {
    matches!(text, "" | "0")
}
