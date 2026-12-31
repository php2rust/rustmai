//! Things that count only one time: the codes of an app
//! (`src/Security/TotpReplayProtection.php`) and the answers of an identity
//! provider (`SamlAuthenticator::isReplayedResponse()`).
//!
//! The original keeps them in a cache. This port makes one small file for each
//! of them: the file system lets only one of two requests make it, also if
//! they come to two processes.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::Path;

use php2rs_compatibility_tools::hash::{Output, hash};

/// Whether one of these ids was already used. All of them are used after this
/// call, until the time `end`. The files are in a directory with this name.
///
/// # Errors
///
/// The directory cannot be written, so that nobody can tell.
pub fn is_used(data: &Path, name: &str, ids: &[&str], end: i64, now: i64) -> io::Result<bool> {
    let directory = data.join(name);
    DirBuilder::new().recursive(true).create(&directory)?;
    remove_old(&directory, now);
    let mut is_known = false;
    for id in ids {
        let name = hash(b"sha256", id.as_bytes(), Output::Hex)
            .map_err(|error| io::Error::other(error.message.to_string_lossy().into_owned()))?;
        let path = directory.join(&*name.to_string_lossy());
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => write!(file, "{end}")?,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => is_known = true,
            Err(error) => return Err(error),
        }
    }
    Ok(is_known)
}

/// Removes the ids of the things that are too old to be valid. A file without
/// a number is one that another request makes at this moment.
fn remove_old(directory: &Path, now: i64) {
    let Ok(files) = fs::read_dir(directory) else {
        return;
    };
    for path in files.filter_map(|file| Some(file.ok()?.path())) {
        let end = fs::read_to_string(&path).ok();
        let end = end.and_then(|end| end.parse::<i64>().ok());
        if end.is_some_and(|end| end <= now)
            && let Err(error) = fs::remove_file(&path)
            && error.kind() != ErrorKind::NotFound
        {
            tracing::warn!("The file {} cannot be removed: {error}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::is_used;

    const NOW: i64 = 1_000_000;

    #[rstest]
    #[case::same_answer(&["_a", "_b"], NOW, true)]
    #[case::same_assertion(&["_c", "_b"], NOW, true)]
    #[case::other_answer(&["_c", "_d"], NOW, false)]
    #[case::before_the_end(&["_a"], NOW + 479, true)]
    #[case::after_the_end(&["_a"], NOW + 480, false)]
    fn second_answer(
        #[case] ids: &[&str],
        #[case] now: i64,
        #[case] expected: bool,
    ) -> std::io::Result<()> {
        let data = tempfile::tempdir()?;
        is_used(data.path(), "saml", &["_a", "_b"], NOW + 480, NOW)?;
        assert_eq!(is_used(data.path(), "saml", ids, now + 1, now)?, expected);
        Ok(())
    }
}
