//! `Service/TaskAttachmentStorage.php`: the pictures of the tasks. Only the
//! controller gives them to the browser.

use std::fs;
use std::path::{Path, PathBuf};

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::exception::Throwable;

pub(crate) const MIME_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
pub(crate) const MAX_SIZE: i64 = 10 * 1024 * 1024;
const NAME_LENGTH: i64 = 16;

/// The directory with the pictures.
pub(crate) struct Storage(PathBuf);

impl Storage {
    pub(crate) fn new(data: &Path) -> Self {
        Self(data.join("kanban/attachments"))
    }

    /// `getPath($filename)`.
    pub(crate) fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    /// `save($file)`: stores the file with a new name, or gives the reason why
    /// it cannot.
    pub(crate) fn save(&self, file: &UploadedFile) -> Result<Result<String, String>, Throwable> {
        if fs::create_dir_all(&self.0).is_err() {
            return Ok(Err("kanban.attachment.storage_unavailable".to_owned()));
        }
        let known = file.file().guess_extension().map_err(throwable)?;
        let sent = || {
            let extension = file.get_client_original_extension();
            extension.to_string_lossy().into_owned()
        };
        let extension = known.unwrap_or_else(sent).to_lowercase();
        let extension = if extension.is_empty() {
            "bin"
        } else {
            &extension
        };
        let random = random_bytes(NAME_LENGTH).map_err(throwable)?;
        let name = format!("{}.{extension}", String::from_utf8_lossy(&bin2hex(&random)));
        let directory = self.0.as_os_str().as_encoded_bytes();
        let stored = file.move_to(directory, Some(name.as_bytes()));
        Ok(stored.map(|_| name).map_err(|error| error.to_string()))
    }

    /// `delete($filename)`. A file that is not there is not a problem.
    pub(crate) fn delete(&self, file: &str) {
        let _ = fs::remove_file(self.path(file));
    }
}
