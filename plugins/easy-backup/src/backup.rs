//! `Service/EasyBackupService.php`: makes, lists and deletes the backups.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use kimai_rs::constants::{SOFTWARE, VERSION};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use serde_json::json;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::program::{Database, Failure, Program, reported};
use crate::settings::Settings;

pub(crate) const MANIFEST: &str = "manifest.json";
pub(crate) const DUMP: &str = "database_dump.sql";
const IGNORE: &str = ".gitignore";
const LOG: &str = "easybackup.log";
/// `BACKUP_NAME_DATE_FORMAT`.
const NAME_FORMAT: &str = "Y-m-d_His";
/// The name of a backup, with `0` for each digit.
const NAME_PATTERN: &str = "0000-00-00_000000.zip";
const MEGABYTE: f64 = 1_048_576.0;
/// The part of a dump that can be the help of the program.
const START: u64 = 4096;

/// `LOG_*_PREFIX`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Level {
    Info,
    Warning,
    Error,
}

impl Level {
    const fn name(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }
}

/// A stored backup.
pub(crate) struct Backup {
    pub(crate) name: String,
    pub(crate) megabytes: f64,
    changed: SystemTime,
}

/// The backups of this program.
pub(crate) struct Backups {
    pub(crate) settings: Settings,
    /// The folder of the program.
    pub(crate) root: PathBuf,
    /// The folder of the backups.
    pub(crate) directory: PathBuf,
    address: String,
}

/// `REGEX_BACKUP_ZIP_NAME`.
pub(crate) fn is_name(name: &str) -> bool {
    let is_same = |(byte, pattern): (u8, u8)| match pattern {
        b'0' => byte.is_ascii_digit(),
        _ => byte == pattern,
    };
    name.len() == NAME_PATTERN.len() && name.bytes().zip(NAME_PATTERN.bytes()).all(is_same)
}

/// The text for an error of a file.
pub(crate) fn failed(path: &Path) -> impl Fn(io::Error) -> Failure {
    move |error| format!("{}: {error}", path.display())
}

/// The files below a folder, and the folders without a file.
pub(crate) fn files(directory: &Path) -> Result<Vec<PathBuf>, Failure> {
    let mut found = Vec::new();
    let mut open = vec![directory.to_owned()];
    while let Some(folder) = open.pop() {
        let mut is_empty = true;
        for entry in fs::read_dir(&folder).map_err(failed(&folder))? {
            let entry = entry.map_err(failed(&folder))?;
            is_empty = false;
            let kind = entry.file_type().map_err(failed(&entry.path()))?;
            if kind.is_dir() {
                open.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
        if is_empty && folder != directory {
            found.push(folder);
        }
    }
    found.sort();
    Ok(found)
}

/// Copies a file and makes the folders for it.
pub(crate) fn copy(source: &Path, target: &Path) -> Result<(), Failure> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(failed(folder))?;
    }
    fs::copy(source, target).map(drop).map_err(failed(source))
}

impl Backups {
    pub(crate) fn new(services: &Services) -> Result<Self, Failure> {
        let data = &services.config().data_dir;
        let data = std::path::absolute(data).map_err(failed(data))?;
        let settings = Settings::new(&services.configuration);
        let root = data.parent().and_then(Path::parent).unwrap_or(&data);
        Ok(Self {
            directory: root.join(settings.directory.replace('\\', "/")),
            root: root.to_owned(),
            settings,
            address: services.config().database_url.clone(),
        })
    }

    /// `log($logLevel, $message)`.
    pub(crate) fn log(&self, level: Level, message: &str) -> Result<(), Failure> {
        let write = || -> io::Result<()> {
            fs::create_dir_all(&self.directory)?;
            let path = self.directory.join(LOG);
            let mut file = OpenOptions::new().append(true).create(true).open(path)?;
            let time = DateTimeImmutable::now().format("Y-m-d H:i:s");
            writeln!(file, "[{time}] {}: {message}", level.name())
        };
        write().map_err(|_| "filesystem.mkdir.error.backupDir".to_owned())
    }

    pub(crate) fn info(&self, message: &str) -> Result<(), Failure> {
        self.log(Level::Info, message)
    }

    /// The log of the last action.
    pub(crate) fn last_log(&self) -> Option<String> {
        let text = fs::read(self.directory.join(LOG)).ok()?;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    /// Starts a new log.
    pub(crate) fn clear_log(&self) -> Result<(), Failure> {
        let path = self.directory.join(LOG);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(&path)(error)),
            _ => Ok(()),
        }
    }

    pub(crate) fn database(&self) -> Result<Database, Failure> {
        Database::new(&self.address)
    }

    /// `createBackup()`: the log. An error is also in the log, and leaves no
    /// file with a part of the data.
    pub(crate) fn create(&self) -> Result<String, Failure> {
        self.clear_log()?;
        self.info("--- S T A R T   C R E A T I N G   B A C K U P ---")?;
        let name = DateTimeImmutable::now().format(NAME_FORMAT);
        let folder = self.directory.join(&name);
        self.info(&format!("Creating backup dir '{}'.", folder.display()))?;
        // An action of the same second has the same name.
        fs::create_dir(&folder).map_err(failed(&folder))?;
        let archive = self.directory.join(format!("{name}.zip"));
        let result = self.fill(&folder, &archive);
        self.info(&format!("Remove temp dir '{}'.", folder.display()))?;
        fs::remove_dir_all(&folder).map_err(failed(&folder))?;
        if let Err(error) = result {
            self.log(Level::Error, &error)?;
            // There is perhaps no archive yet.
            fs::remove_file(&archive).ok();
            return Err(error);
        }
        self.delete_old()?;
        self.info("--- F I N I S H E D   C R E A T I N G   B A C K U P ---")?;
        Ok(self.last_log().unwrap_or_default())
    }

    /// Puts all parts of a backup into the archive.
    fn fill(&self, folder: &Path, archive: &Path) -> Result<(), Failure> {
        let ignore = self.directory.join(IGNORE);
        if !ignore.exists() {
            fs::write(&ignore, "*").map_err(failed(&ignore))?;
        }
        self.write_manifest(folder)?;
        self.info("Get files and dirs to backup.")?;
        for path in &self.settings.paths {
            self.add_path(path, folder)?;
        }
        self.dump_database(&folder.join(DUMP))?;
        self.info(&format!(
            "Start zipping '{}' to '{}'.",
            folder.display(),
            archive.display()
        ))?;
        pack(folder, archive)
    }

    /// The version of the program and the commit of its files.
    fn write_manifest(&self, folder: &Path) -> Result<(), Failure> {
        let path = folder.join(MANIFEST);
        self.info(&format!("Creating manifest file '{}'.", path.display()))?;
        self.info("Executing 'git rev-parse HEAD'.")?;
        let git = Command::new("git").args(["rev-parse", "HEAD"]).output();
        let git = git.ok().filter(|output| output.status.success());
        let git = git.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
        match &git {
            Some(commit) => self.info(&format!("Git commit hash: {commit}"))?,
            None => self.log(Level::Warning, "No output received from the command.")?,
        }
        let manifest = json!({
            "git": git.as_deref().unwrap_or("not available"),
            "version": VERSION,
            "software": format!("{SOFTWARE} - {VERSION}"),
        });
        fs::write(&path, format!("{manifest:#}")).map_err(failed(&path))
    }

    /// Copies a file or a folder of the program.
    fn add_path(&self, name: &str, folder: &Path) -> Result<(), Failure> {
        let name = name.replace('\\', "/");
        let name = name.trim_start_matches('/');
        let (source, target) = (self.root.join(name), folder.join(name));
        self.info(&format!("Start to backup '{}'.", source.display()))?;
        if source.is_file() {
            self.info(&format!(
                "It's a file. Start to copy it to '{}'.",
                target.display()
            ))?;
            return copy(&source, &target);
        }
        if !source.is_dir() {
            let message = format!("Path '{}' does not exist.", source.display());
            return self.log(Level::Warning, &message);
        }
        self.info(&format!(
            "It's a directory. Start to mirror it to '{}'.",
            target.display()
        ))?;
        fs::create_dir_all(&target).map_err(failed(&target))?;
        for file in files(&source)? {
            // The backups are not a part of a backup.
            if file.starts_with(&self.directory) {
                continue;
            }
            let Ok(name) = file.strip_prefix(&source) else {
                continue;
            };
            let target = target.join(name);
            if file.is_file() {
                copy(&file, &target)?;
            } else if file.is_symlink() {
                let message = format!("'{}' is a link to no file.", file.display());
                self.log(Level::Warning, &message)?;
            } else {
                fs::create_dir_all(&target).map_err(failed(&target))?;
            }
        }
        Ok(())
    }

    /// `backupDatabase($sqlDumpName)`.
    fn dump_database(&self, path: &Path) -> Result<(), Failure> {
        self.info("Start database backup.")?;
        let database = self.database()?;
        self.info(&format!("Used database: '{}'.", database.scheme()))?;
        if !database.has_program() {
            return Ok(());
        }
        let program = Program::new(&self.settings.dump_command, &database, path)?;
        self.info(&format!("Creating '{}'.", path.display()))?;
        let file = File::create(path).map_err(failed(path))?;
        let output = program.run(Some(file))?;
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
        // A program that does not understand its arguments can print its help.
        let mut start = Vec::new();
        let dump = File::open(path).map_err(failed(path))?;
        dump.take(START)
            .read_to_end(&mut start)
            .map_err(failed(path))?;
        let start = String::from_utf8_lossy(&start).to_lowercase();
        if start.is_empty() || start.contains("usage: mysqldump") {
            return Err("The command for the database gives no data.".to_owned());
        }
        Ok(())
    }

    /// `getExistingBackups()`: the newest is the first one.
    pub(crate) fn existing(&self) -> Result<Vec<Backup>, Failure> {
        let mut backups = Vec::new();
        if !self.directory.exists() {
            return Ok(backups);
        }
        for entry in fs::read_dir(&self.directory).map_err(failed(&self.directory))? {
            let entry = entry.map_err(failed(&self.directory))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let data = entry.metadata().map_err(failed(&entry.path()))?;
            if !data.is_file() || !is_name(&name) {
                continue;
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "the page shows three decimals of a megabyte"
            )]
            let megabytes = data.len() as f64 / MEGABYTE;
            backups.push(Backup {
                name,
                megabytes,
                changed: data.modified().map_err(failed(&entry.path()))?,
            });
        }
        backups.sort_by(|a, b| b.name.cmp(&a.name));
        Ok(backups)
    }

    /// `deleteOldBackups()`.
    fn delete_old(&self) -> Result<(), Failure> {
        let mut backups = self.existing()?;
        let count = backups.len();
        let Some(amount) = self.settings.amount.filter(|amount| count > *amount) else {
            return Ok(());
        };
        self.info(&format!(
            "Delete old backups. Max. amount to keep: {amount}; Existing: {count}"
        ))?;
        backups.sort_by_key(|backup| backup.changed);
        backups.truncate(count - amount);
        for backup in backups {
            let path = self.directory.join(&backup.name);
            fs::remove_file(&path).map_err(failed(&path))?;
            self.info(&format!("Deleted backup '{}'", path.display()))?;
        }
        Ok(())
    }
}

/// `zipData($source, $destination)`.
fn pack(folder: &Path, archive: &Path) -> Result<(), Failure> {
    let failure = |error: zip::result::ZipError| format!("{}: {error}", archive.display());
    let file = File::create_new(archive).map_err(failed(archive))?;
    let mut writer = ZipWriter::new(file);
    for path in files(folder)? {
        let name = path.strip_prefix(folder).unwrap_or(&path);
        // The format also allows files of more than 4 GB.
        let options = SimpleFileOptions::default().large_file(true);
        if path.is_dir() {
            writer
                .add_directory_from_path(name, options)
                .map_err(failure)?;
            continue;
        }
        writer
            .start_file_from_path(name, options)
            .map_err(failure)?;
        let mut content = File::open(&path).map_err(failed(&path))?;
        io::copy(&mut content, &mut writer).map_err(failed(&path))?;
    }
    writer.finish().map(drop).map_err(failure)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::backup("2026-01-31_120000.zip", true)]
    #[case::folder("../2026-01-31_120000.zip", false)]
    #[case::letters("2026-01-3x_120000.zip", false)]
    #[case::other_end("2026-01-31_120000.sql", false)]
    #[case::end_of_line("2026-01-31_120000.zip\n", false)]
    fn knows_the_name_of_a_backup(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(is_name(name), expected);
    }
}
