//! `Service/TokenEncryptor.php`: the database has no token as a plain text.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use crypto_secretbox::aead::Aead as _;
use crypto_secretbox::{KeyInit as _, Nonce, XSalsa20Poly1305};
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::random::random_bytes;
use sha2::{Digest as _, Sha256};

const PREFIX: &str = "enc1:";
/// `SODIUM_CRYPTO_SECRETBOX_NONCEBYTES`.
const NONCE_LENGTH: usize = 24;
const RANDOM_BYTES: i64 = 24;

/// The key comes from the secret of the installation.
pub(crate) struct Encryptor(XSalsa20Poly1305);

impl Encryptor {
    pub(crate) fn new(secret: &str) -> Self {
        let key = Sha256::digest(format!("kimai-google-calendar|{secret}"));
        let key: [u8; 32] = key.into();
        Self(XSalsa20Poly1305::new(&key.into()))
    }

    /// `encrypt($plain)`.
    pub(crate) fn encrypt(&self, plain: &str) -> Result<String, Thrown> {
        if plain.is_empty() {
            return Ok(String::new());
        }
        let mut data = random_bytes(RANDOM_BYTES)?;
        let secret_box = self.0.encrypt(Nonce::from_slice(&data), plain.as_bytes());
        let secret_box =
            secret_box.map_err(|_| Thrown::new("SodiumException", "The text is too long.", 0))?;
        data.extend(secret_box);
        Ok(format!("{PREFIX}{}", STANDARD.encode(data)))
    }

    /// `decrypt($cipher)`: empty when the text cannot be read. An older text
    /// can be a plain one.
    pub(crate) fn decrypt(&self, cipher: &str) -> String {
        let Some(data) = cipher.strip_prefix(PREFIX) else {
            return cipher.to_owned();
        };
        let data = STANDARD.decode(data).unwrap_or_default();
        let Some((nonce, secret_box)) = data.split_at_checked(NONCE_LENGTH) else {
            return String::new();
        };
        let plain = self.0.decrypt(Nonce::from_slice(nonce), secret_box);
        plain
            .ok()
            .and_then(|plain| String::from_utf8(plain).ok())
            .unwrap_or_default()
    }
}
