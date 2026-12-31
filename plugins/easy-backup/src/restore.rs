//! The parts of `Controller/EasyBackupController.php` that bring a backup
//! back.
//!
//! The original moves a file only if the program must not write to it, so
//! usually it changes no file. This port brings all files back.

use std::fs::{self, File};
use std::path::Path;

use zip::ZipArchive;

use crate::backup::{Backups, DUMP, Level, MANIFEST, copy, failed, files};
use crate::program::{Failure, Program, reported};

/// The files of a backup that are not files of the program.
const OWN_FILES: [&str; 2] = [DUMP, MANIFEST];

impl Backups {
    /// `unzip($source, $destination)`.
    fn unpack(&self, name: &str, folder: &Path) -> Result<(), Failure> {
        let path = self.directory.join(name);
        self.info(&format!(
            "Start unzipping '{}' to '{}'.",
            path.display(),
            folder.display()
        ))?;
        let file = File::open(&path).map_err(failed(&path))?;
        let failure = |error: zip::result::ZipError| format!("{}: {error}", path.display());
        let mut archive = ZipArchive::new(file).map_err(failure)?;
        self.info(&format!("Extracting to '{}'.", folder.display()))?;
        fs::create_dir(folder).map_err(failed(folder))?;
        archive.extract(folder).map_err(failure)
    }

    /// Does something with the files of a backup.
    fn with_files<T>(
        &self,
        name: &str,
        work: impl FnOnce(&Path) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let folder = self.directory.join(name.trim_end_matches(".zip"));
        let result = self.unpack(name, &folder).and_then(|()| work(&folder));
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(failed(&folder))?;
        }
        result
    }

    /// The names of the files in a backup.
    pub(crate) fn names(&self, name: &str) -> Result<Vec<String>, Failure> {
        self.with_files(name, |folder| {
            let names = files(folder)?.into_iter().filter(|path| path.is_file());
            let names = names.filter_map(|path| {
                let name = path.strip_prefix(folder).ok()?;
                Some(name.to_string_lossy().into_owned())
            });
            Ok(names.collect())
        })
    }

    /// `restoreAction()`. An error is also in the log.
    pub(crate) fn restore(&self, name: &str) -> Result<(), Failure> {
        self.clear_log()?;
        self.info("--- S T A R T   R E S T O R E ---")?;
        let result = self.with_files(name, |folder| {
            self.restore_database(&folder.join(DUMP))?;
            self.restore_files(folder)
        });
        if let Err(error) = &result {
            self.log(Level::Error, error)?;
        }
        result
    }

    /// `restoreMySQLDump($restoreDir)`.
    fn restore_database(&self, dump: &Path) -> Result<(), Failure> {
        self.info("Start restoring MySQL dump.")?;
        let database = self.database()?;
        if !database.has_program() {
            return Ok(());
        }
        let program = Program::new(&self.settings.restore_command, &database, dump)?;
        let output = program.run(None)?;
        let message = reported(&output);
        if !output.status.success() {
            return Err(if message.is_empty() {
                output.status.to_string()
            } else {
                message
            });
        }
        if !message.is_empty() {
            self.log(Level::Warning, &message)?;
        }
        self.info("Restored MySQL database.")
    }

    /// `restoreDirsAndFiles($restoreDir)`.
    fn restore_files(&self, folder: &Path) -> Result<(), Failure> {
        self.info("Start restoring files and dirs.")?;
        self.info(&format!(
            "Blacklist of files not to move: {}",
            OWN_FILES.join(", ")
        ))?;
        for path in files(folder)? {
            let Ok(name) = path.strip_prefix(folder) else {
                continue;
            };
            if !path.is_file() || OWN_FILES.iter().any(|own| name == Path::new(own)) {
                continue;
            }
            let target = self.root.join(name);
            self.info(&format!(
                "Copying '{}' to '{}'.",
                path.display(),
                target.display()
            ))?;
            copy(&path, &target)?;
        }
        Ok(())
    }
}
