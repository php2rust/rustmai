//! The files of the stored invoices (`src/Invoice/InvoiceService.php`).

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use php2rs_compatibility_tools::value::Thrown;

/// The directory in that for the data of this program.
const DIRECTORY: &str = "invoices";
/// The number of characters that is too many for the name of a file.
const LIMIT: usize = 150;

/// An error that the page shows.
fn exception(message: String) -> Thrown {
    Thrown::new("Exception", message, 0)
}

/// The directory with the files.
#[derive(Debug, Clone)]
pub struct Archive(PathBuf);

impl Archive {
    /// The archive below the directory for the data.
    pub fn new(data: &Path) -> Self {
        Self(data.join(DIRECTORY))
    }

    /// `getInvoiceFile($invoice)`: the file with this name, or `None` if it
    /// is not in the directory.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        let is_plain = Path::new(name).file_name() == Some(name.as_ref());
        let path = self.0.join(name);
        (is_plain && path.is_file()).then_some(path)
    }

    /// `saveGeneratedInvoice($event)`: never changes a file that is there.
    ///
    /// # Errors
    ///
    /// The name is too long, there is a file with this name, or the directory
    /// cannot be changed.
    pub fn store(&self, name: &str, content: &[u8]) -> Result<(), Thrown> {
        if name.chars().count() >= LIMIT {
            return Err(exception(format!(
                "Invoice filename \"{name}\" is too long, max. {LIMIT} characters allowed"
            )));
        }
        if self.find(name).is_some() {
            return Err(exception(format!("Invoice \"{name}\" already exists")));
        }
        let store = || {
            fs::create_dir_all(&self.0)?;
            fs::File::create_new(self.0.join(name))?.write_all(content)
        };
        store().map_err(|error| exception(format!("Cannot store \"{name}\": {error}")))
    }

    /// Deletes the file, if it is there.
    ///
    /// # Errors
    ///
    /// The directory cannot be changed.
    pub fn remove(&self, name: &str) -> Result<(), Thrown> {
        let Some(path) = self.find(name) else {
            return Ok(());
        };
        fs::remove_file(path)
            .map_err(|error| exception(format!("Cannot delete \"{name}\": {error}")))
    }
}
