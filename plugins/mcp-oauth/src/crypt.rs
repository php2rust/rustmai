//! `CryptTrait` of `league/oauth2-server`, which encrypts a code and a
//! refresh token with the password functions of `defuse/php-encryption`. The
//! format is the same, so a token of the PHP plugin stays valid.

use aes::Aes256;
use aes::cipher::{KeyIvInit as _, StreamCipher as _};
use ctr::Ctr128BE;
use hmac::{Hmac, KeyInit as _, Mac as _};
use pbkdf2::pbkdf2_hmac;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::{bin2hex, hex2bin};
use sha2::{Digest as _, Sha256};

/// `Core::CURRENT_VERSION`.
const VERSION: [u8; 4] = [0xde, 0xf5, 0x02, 0x00];
/// The bytes of a salt, of a key and of a signature.
const LENGTH: usize = 32;
const VECTOR_LENGTH: usize = 16;
const ITERATIONS: u32 = 100_000;
/// What each of the two keys is for.
const SIGNATURE_KEY: &[u8] = b"DefusePHP|V2|KeyForAuthentication";
const ENCRYPTION_KEY: &[u8] = b"DefusePHP|V2|KeyForEncryption";

type Bytes = [u8; LENGTH];

/// The signature of some parts.
fn sign(key: &[u8], parts: &[&[u8]]) -> Result<Hmac<Sha256>, Thrown> {
    let hmac = Hmac::<Sha256>::new_from_slice(key);
    let mut hmac = hmac.map_err(|error| Thrown::new("LogicException", error.to_string(), 0))?;
    for part in parts {
        hmac.update(part);
    }
    Ok(hmac)
}

/// The two keys that a password and a salt give.
struct Keys {
    signature: Bytes,
    encryption: Bytes,
}

impl Keys {
    fn derive(password: &str, salt: &[u8]) -> Result<Self, Thrown> {
        let password = Sha256::digest(password);
        let mut secret = [0; LENGTH];
        pbkdf2_hmac::<Sha256>(&password, salt, ITERATIONS, &mut secret);
        let secret: Bytes = sign(salt, &[&secret])?.finalize().into_bytes().into();
        // The first block of HKDF, which has the length of a key.
        let key = |purpose: &[u8]| -> Result<Bytes, Thrown> {
            Ok(sign(&secret, &[purpose, &[1]])?
                .finalize()
                .into_bytes()
                .into())
        };
        Ok(Self {
            signature: key(SIGNATURE_KEY)?,
            encryption: key(ENCRYPTION_KEY)?,
        })
    }

    fn apply(&self, vector: &[u8; VECTOR_LENGTH], data: &mut [u8]) {
        let mut cipher = Ctr128BE::<Aes256>::new(&self.encryption.into(), &(*vector).into());
        cipher.apply_keystream(data);
    }
}

/// `Crypto::encryptWithPassword($data, $password)`.
pub(crate) fn encrypt(data: &str, password: &str) -> Result<String, Thrown> {
    let salt = random_bytes(32)?;
    let vector = random_bytes(16)?;
    let vector: [u8; VECTOR_LENGTH] = vector
        .try_into()
        .map_err(|_| Thrown::new("LogicException", "There are not enough random bytes.", 0))?;
    let keys = Keys::derive(password, &salt)?;
    let mut data = data.as_bytes().to_vec();
    keys.apply(&vector, &mut data);
    let mut message = [&VERSION[..], &salt, &vector, &data].concat();
    let signature = sign(&keys.signature, &[&message])?.finalize().into_bytes();
    message.extend(signature);
    Ok(String::from_utf8_lossy(&bin2hex(&message)).into_owned())
}

/// `Crypto::decryptWithPassword($text, $password)`: nothing if the password is
/// wrong, or if the text was changed.
pub(crate) fn decrypt(text: &str, password: &str) -> Result<Option<String>, Thrown> {
    let Some(message) = hex2bin(text.as_bytes()) else {
        return Ok(None);
    };
    let parts = || {
        let (signed, signature) = message.split_last_chunk::<LENGTH>()?;
        let rest = signed.strip_prefix(&VERSION)?;
        let (salt, rest) = rest.split_first_chunk::<LENGTH>()?;
        let (vector, data) = rest.split_first_chunk::<VECTOR_LENGTH>()?;
        Some((signed, signature, salt, vector, data))
    };
    let Some((signed, signature, salt, vector, data)) = parts() else {
        return Ok(None);
    };
    let keys = Keys::derive(password, salt)?;
    let is_right = sign(&keys.signature, &[signed])?.verify_slice(signature);
    if is_right.is_err() {
        return Ok(None);
    }
    let mut data = data.to_vec();
    keys.apply(vector, &mut data);
    Ok(String::from_utf8(data).ok())
}
