//! The key files of `Command/GenerateOAuthKeysCommand.php`.

use std::fs::{File, read, write};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use getrandom::SysRng;
use pkcs8::{EncodePrivateKey as _, EncodePublicKey as _, KeyError, LineEnding};
use rsa::PrivateKey;
use sha2::{Digest as _, Sha256};
use tempfile::NamedTempFile;

const BITS: usize = 4096;

/// The two keys as texts.
pub(crate) struct Keys {
    private: String,
    public: String,
    /// The SHA-256 hash of the public key.
    pub fingerprint: String,
}

impl Keys {
    /// Makes a new pair. A passphrase encrypts the private key.
    pub(crate) fn generate(passphrase: Option<&str>) -> Result<Self, pkcs8::Error> {
        let key = PrivateKey::new(&mut SysRng, BITS).map_err(|_| KeyError::Invalid)?;
        let private = match passphrase {
            Some(passphrase) => key.to_pkcs8_encrypted_pem(passphrase, LineEnding::LF)?,
            None => key.to_pkcs8_pem(LineEnding::LF)?,
        };
        let public = key.to_public_key();
        let hash = Sha256::digest(public.to_public_key_der()?);
        let hash: Vec<_> = hash.iter().map(|byte| format!("{byte:02X}")).collect();
        Ok(Self {
            private: private.to_string(),
            public: public.to_public_key_pem(LineEnding::LF)?,
            fingerprint: hash.join(":"),
        })
    }

    /// `writeKeyPairAtomically(…)`: a failure leaves the old files.
    pub(crate) fn write(&self, files: &Files) -> Result<(), String> {
        let Files { private, public } = files;
        let error = |action: &str, kind: &str, path: &Path| {
            format!("Unable to {action} {kind} key at \"{}\".", path.display())
        };
        let new_private = staged(private, &self.private, 0o600)
            .map_err(|_| error("stage", "private", private))?;
        let new_public =
            staged(public, &self.public, 0o644).map_err(|_| error("stage", "public", public))?;
        let old_public = read(public).ok();
        new_public
            .persist(public)
            .map_err(|_| error("install", "public", public))?;
        if new_private.persist(private).is_err() {
            if let Some(old) = old_public {
                write(public, old).map_err(|_| error("restore", "public", public))?;
            }
            return Err(error("install", "private", private));
        }
        Ok(())
    }
}

/// `stageKeyTemp(…)`: a complete file next to its final place.
fn staged(path: &Path, content: &str, mode: u32) -> io::Result<NamedTempFile> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let mut file = NamedTempFile::new_in(directory)?;
    file.write_all(content.as_bytes())?;
    set_mode(file.as_file(), mode)?;
    Ok(file)
}

/// `chmod($path, $mode)`. Other systems have no such modes.
#[cfg(unix)]
fn set_mode(file: &File, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    file.set_permissions(std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_: &File, _: u32) -> io::Result<()> {
    Ok(())
}

/// Only the owner can open the directory.
pub(crate) fn only_for_owner(directory: &Path) -> io::Result<()> {
    if cfg!(unix) {
        set_mode(&File::open(directory)?, 0o700)?;
    }
    Ok(())
}

/// The places of the keys.
pub(crate) struct Files {
    pub private: PathBuf,
    pub public: PathBuf,
}

impl Files {
    pub(crate) fn of(directory: &str) -> Self {
        Self {
            private: format!("{directory}/private.key").into(),
            public: format!("{directory}/public.key").into(),
        }
    }

    pub(crate) fn exist(&self) -> bool {
        self.private.exists() || self.public.exists()
    }
}
