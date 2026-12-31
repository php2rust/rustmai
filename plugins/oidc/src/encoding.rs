//! `IdToken::encode()` and `IdToken::decode()`: base64 for an address.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::failure::Failure;

pub(crate) fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Only the one text that [`encode`] gives is valid.
pub(crate) fn decode(text: &str) -> Result<Vec<u8>, Failure> {
    let bytes = URL_SAFE_NO_PAD.decode(text).ok();
    let bytes = bytes.filter(|bytes| !bytes.is_empty());
    bytes.ok_or(Failure("Invalid OIDC token encoding."))
}
