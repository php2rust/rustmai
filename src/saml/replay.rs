//! `SamlAuthenticator::isReplayedResponse()`: each answer of the identity
//! provider signs a user in only one time.
//!
//! The original keeps the ids in a cache. This port makes one small file for
//! each id: the file system lets only one of two requests make it, also if they
//! come to two processes.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::Path;

use php2rs_compatibility_tools::hash::{Output, hash};

use super::toolkit::CLOCK_DRIFT;

/// The directory for the files, in the directory of the data.
const DIRECTORY: &str = "saml";
/// `REPLAY_FALLBACK_LIFETIME`, in seconds.
const FALLBACK_LIFETIME: i64 = 86_400;
/// The shortest time, in seconds, against wrong clocks.
const MIN_LIFETIME: i64 = 60;

/// Whether one of these ids was already used. All of them are used after this
/// call.
///
/// # Errors
///
/// The directory cannot be written, so that nobody can tell.
pub(super) fn is_replayed(
    data: &Path,
    ids: &[&str],
    not_on_or_after: Option<i64>,
    now: i64,
) -> io::Result<bool> {
    let directory = data.join(DIRECTORY);
    DirBuilder::new().recursive(true).create(&directory)?;
    remove_old(&directory, now);
    let end = not_on_or_after.map_or(now + FALLBACK_LIFETIME, |end| end + CLOCK_DRIFT);
    let end = end.max(now + MIN_LIFETIME);
    let mut is_replayed = false;
    for id in ids {
        let name = hash(b"sha256", id.as_bytes(), Output::Hex)
            .map_err(|error| io::Error::other(error.message.to_string_lossy().into_owned()))?;
        let path = directory.join(&*name.to_string_lossy());
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => write!(file, "{end}")?,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => is_replayed = true,
            Err(error) => return Err(error),
        }
    }
    Ok(is_replayed)
}

/// Removes the ids of the answers that are too old to be valid. A file without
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

    use super::is_replayed;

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
        is_replayed(data.path(), &["_a", "_b"], Some(NOW + 300), NOW)?;
        assert_eq!(is_replayed(data.path(), ids, None, now)?, expected);
        Ok(())
    }
}
