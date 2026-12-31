//! `Push/ChangeMarker.php`: a file for each user, which changes with the time
//! records of the user.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, process};

/// The directory of the files, in the directory of the data.
const DIRECTORY: &str = "app-push/changes";

/// The file of one user.
pub(crate) struct ChangeMarker(PathBuf);

impl ChangeMarker {
    pub(crate) fn new(data: &Path, user: i64) -> Self {
        Self(data.join(DIRECTORY).join(user.to_string()))
    }

    /// `mark($userId)`. An app asks the API too when it opens, so an error only makes the
    /// news late.
    pub(crate) fn mark(&self) {
        let time = SystemTime::now().duration_since(UNIX_EPOCH);
        let time = time.unwrap_or_default().as_secs_f64();
        let directory = self.0.parent().map_or(Ok(()), fs::create_dir_all);
        let text = format!("{time}-{}", process::id());
        if let Err(error) = directory.and_then(|()| fs::write(&self.0, text)) {
            tracing::warn!("app_push: {}: {error}", self.0.display());
        }
    }

    /// `read($userId)`: an empty text if nothing changed yet.
    pub(crate) fn read(&self) -> String {
        fs::read_to_string(&self.0).unwrap_or_default()
    }
}
