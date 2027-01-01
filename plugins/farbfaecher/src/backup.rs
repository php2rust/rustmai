//! `Service/ColorWriter.php`, `Model/RestoreEffect.php`,
//! `Model/RestoreEntry.php`, `Model/RestorePreview.php` and
//! `Model/WriteResult.php`: stores the new colors, and a file with the old ones
//! for each change.

use std::path::PathBuf;
use std::{fs, io};

use kimai_rs::doctrine::entity::{read, read_text, text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT};
use kimai_rs::error::throwable;
use kimai_rs::pagination::{Page, Pagination};
use kimai_rs::services::Services;
use kimai_rs::{color, own_field};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use serde::{Deserialize, Serialize};
use symfony_http_kernel::exception::Throwable;

use crate::LOCK_FIELD;
use crate::graph::{Key, Kind};
use crate::oklab::Hex;

const PAGE_SIZE: i64 = 20;
const MAX_BACKUPS: usize = 100;
/// The name of a file, with `0` for each digit and `x` for a part of a
/// hexadecimal number.
const NAME: &str = "backup-00000000-000000-xxxxxx";

/// `BackupException`: nothing changed, because the file cannot be written.
#[derive(Debug)]
pub(crate) enum Failure {
    Backup(String),
    Other(Throwable),
}

impl From<Thrown> for Failure {
    fn from(error: Thrown) -> Self {
        Self::Other(throwable(error))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredChange {
    key: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    old: Option<String>,
    #[serde(default)]
    new: Option<String>,
}

/// The content of a file.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Backup {
    created: String,
    user: String,
    label: String,
    changes: Vec<StoredChange>,
}

/// `RestoreEffect`: what happens to an entity when the user restores a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    Reset,
    Unchanged,
    Reverted,
    Changed,
    Locked,
    Deleted,
}

impl Effect {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Reset => "reset",
            Self::Unchanged => "unchanged",
            Self::Reverted => "reverted",
            Self::Changed => "changed",
            Self::Locked => "locked",
            Self::Deleted => "deleted",
        }
    }

    const fn is_skipped(self) -> bool {
        matches!(self, Self::Reverted | Self::Changed | Self::Deleted)
    }
}

/// `RestoreEntry`.
#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) old: Option<String>,
    pub(crate) new: Option<String>,
    pub(crate) effect: Effect,
}

/// `RestorePreview`.
#[derive(Debug)]
pub(crate) struct Preview {
    pub(crate) created: String,
    pub(crate) user: String,
    pub(crate) label: String,
    pub(crate) entries: Vec<Entry>,
}

/// `WriteResult`.
#[derive(Debug, Default)]
pub(crate) struct Written {
    pub(crate) count: usize,
    pub(crate) backup: Option<String>,
    pub(crate) skipped: usize,
    pub(crate) locked: usize,
}

/// `ColorWriter`.
pub(crate) struct Backups<'a> {
    services: &'a Services,
    directory: PathBuf,
}

/// `BACKUP_ID`.
fn is_name(name: &str) -> bool {
    let is_same = |(byte, pattern): (u8, u8)| match pattern {
        b'0' => byte.is_ascii_digit(),
        b'x' => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        _ => byte == pattern,
    };
    name.len() == NAME.len() && name.bytes().zip(NAME.bytes()).all(is_same)
}

/// `getColor()` of an entity.
fn color_of(entity: &Object) -> Result<Option<String>, Thrown> {
    let stored = text(&read(entity, "color")?);
    Ok(stored.filter(|stored| stored != color::DEFAULT))
}

/// `isLocked($entity)`.
fn is_locked(entity: &Object) -> Result<bool, Thrown> {
    let field = own_field::field(entity, LOCK_FIELD)?;
    let value = field.map(|field| read(&field, "value")).transpose()?;
    Ok(value.is_some_and(|value| value.is_truthy()))
}

impl<'a> Backups<'a> {
    pub(crate) fn new(services: &'a Services) -> Self {
        Self {
            directory: services.config().data_dir.join("farbfaecher"),
            services,
        }
    }

    /// `find($key)`.
    fn find(&self, key: &str) -> Result<Option<Object>, Thrown> {
        let Some(Key { kind, id: Some(id) }) = Key::parse(key) else {
            return Ok(None);
        };
        let class = match kind {
            Kind::Customer => CUSTOMER,
            Kind::Project => PROJECT,
            Kind::Activity => ACTIVITY,
        };
        run_now(self.services.database.manager()?.find(class, id.into()))
    }

    /// `apply($colors, $label, $user)`. An entity without a color in the list
    /// loses its own one.
    pub(crate) fn apply(
        &self,
        colors: &[(String, Option<Hex>)],
        label: &str,
        user: &str,
    ) -> Result<Written, Failure> {
        let mut changes = Vec::new();
        let mut entities = Vec::new();
        let mut locked = 0;
        for (key, new) in colors {
            let Some(entity) = self.find(key)? else {
                continue;
            };
            let old = color_of(&entity)?;
            let new = new.map(|color| color.to_string());
            if old == new {
                continue;
            }
            if is_locked(&entity)? {
                locked += 1;
                continue;
            }
            changes.push(StoredChange {
                key: key.clone(),
                name: Some(read_text(&entity, "name")?),
                old,
                new,
            });
            entities.push(entity);
        }
        if changes.is_empty() {
            return Ok(Written {
                locked,
                ..Written::default()
            });
        }
        let backup = Backup {
            created: DateTimeImmutable::now().format("c"),
            user: user.to_owned(),
            label: label.to_owned(),
            changes,
        };
        let name = self.store(&backup)?;
        let manager = self.services.database.manager()?;
        for (entity, change) in entities.iter().zip(&backup.changes) {
            let new = change.new.as_deref().map_or(Value::Null, Value::from);
            write(entity, "color", new)?;
            manager.persist(entity)?;
        }
        run_now(manager.flush())?;
        self.delete_old(&name);
        Ok(Written {
            count: entities.len(),
            backup: Some(name),
            skipped: 0,
            locked,
        })
    }

    /// `listBackups($page)`: the newest comes first.
    pub(crate) fn list(&self, page: i64) -> Page {
        let names = self.names();
        let total = i64::try_from(names.len()).unwrap_or(i64::MAX);
        let pagination = Pagination::new(total, PAGE_SIZE, page.max(1));
        let (offset, size) = (pagination.offset(), pagination.size);
        let number = |number| usize::try_from(number).unwrap_or_default();
        let names = names.iter().skip(number(offset)).take(number(size));
        let records = names.filter_map(|name| {
            let backup = self.read(name)?;
            let count = i64::try_from(backup.changes.len()).unwrap_or(i64::MAX);
            let summary = StdClass::object(php_array![
                "id" => name.as_str(),
                "created" => backup.created,
                "user" => backup.user,
                "label" => backup.label,
                "count" => count,
            ]);
            summary.as_object().cloned()
        });
        Page {
            records: records.collect(),
            pagination,
        }
    }

    /// `hasBackup($backupId)`.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.read(name).is_some()
    }

    /// `preview($backupId)`.
    pub(crate) fn preview(&self, name: &str) -> Result<Option<Preview>, Thrown> {
        let Some(backup) = self.read(name) else {
            return Ok(None);
        };
        let entries = backup.changes.into_iter().map(|change| self.judge(change));
        Ok(Some(Preview {
            entries: entries.collect::<Result<_, _>>()?,
            created: backup.created,
            user: backup.user,
            label: backup.label,
        }))
    }

    /// `restore($backupId, $label, $user)`.
    pub(crate) fn restore(&self, name: &str, label: &str, user: &str) -> Result<Written, Failure> {
        let Some(preview) = self.preview(name)? else {
            return Ok(Written::default());
        };
        let (skipped, wanted): (Vec<_>, Vec<_>) = preview
            .entries
            .into_iter()
            .partition(|entry| entry.effect.is_skipped());
        let colors = wanted.into_iter().map(|entry| {
            let old = entry.old.and_then(|color| Hex::parse(&color));
            (entry.key, old)
        });
        let colors: Vec<_> = colors.collect();
        Ok(Written {
            skipped: skipped.len(),
            ..self.apply(&colors, label, user)?
        })
    }

    /// `judge($change)` and `effect($entity, $old, $new)`.
    fn judge(&self, change: StoredChange) -> Result<Entry, Thrown> {
        let effect = match self.find(&change.key)? {
            None => Effect::Deleted,
            Some(entity) => {
                let current = color_of(&entity)?;
                let target = change.old.as_deref().and_then(Hex::parse);
                let is_target = current == target.map(|color| color.to_string());
                match (current == change.new, is_target) {
                    (false, true) => Effect::Reverted,
                    (false, false) => Effect::Changed,
                    (true, true) => Effect::Unchanged,
                    (true, false) if is_locked(&entity)? => Effect::Locked,
                    (true, false) => Effect::Reset,
                }
            }
        };
        Ok(Entry {
            name: change.name.unwrap_or_default(),
            key: change.key,
            old: change.old,
            new: change.new,
            effect,
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(format!("{name}.json"))
    }

    /// `writeBackup($data)`: the name of the new file.
    fn store(&self, backup: &Backup) -> Result<String, Failure> {
        let failed = |action: &str, path: &PathBuf, error: &dyn std::error::Error| {
            Failure::Backup(format!("Cannot {action} {}: {error}", path.display()))
        };
        fs::create_dir_all(&self.directory)
            .map_err(|error| failed("create backup directory", &self.directory, &error))?;
        let time = DateTimeImmutable::now().format("Ymd-His");
        let random = bin2hex(&random_bytes(3)?);
        let name = format!("backup-{time}-{}", String::from_utf8_lossy(&random));
        let path = self.path(&name);
        let failed = |error: io::Error| failed("write backup", &path, &error);
        let json = serde_json::to_vec_pretty(backup).map_err(|error| failed(error.into()))?;
        if let Err(error) = fs::write(&path, json) {
            // The file can have a part of the content.
            let _removed = fs::remove_file(&path);
            return Err(failed(error));
        }
        Ok(name)
    }

    /// `deleteOldBackups($newBackupId)`. A file with a wrong time stays.
    fn delete_old(&self, new: &str) {
        let now = DateTimeImmutable::now().get_timestamp();
        let names = self.names().into_iter().filter(|name| name != new);
        let times = names.filter_map(|name| {
            let created = self.read(&name)?.created;
            let time = DateTimeImmutable::new(&created, None).ok()?.get_timestamp();
            (!created.is_empty() && time <= now).then_some((time, name))
        });
        let mut times: Vec<_> = times.collect();
        times.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        for (_, name) in times.iter().skip(MAX_BACKUPS - 1) {
            if let Err(error) = fs::remove_file(self.path(name)) {
                tracing::warn!("the old backup {name} cannot be deleted: {error}");
            }
        }
    }

    /// `backupFiles()`: the newest name comes first.
    fn names(&self) -> Vec<String> {
        let files = fs::read_dir(&self.directory).into_iter().flatten();
        let names = files.filter_map(|file| {
            let name = file.ok()?.file_name().into_string().ok()?;
            let name = name.strip_suffix(".json")?;
            is_name(name).then(|| name.to_owned())
        });
        let mut names: Vec<_> = names.collect();
        names.sort_unstable_by(|one, other| other.cmp(one));
        names
    }

    /// `readBackup($backupId)`.
    fn read(&self, name: &str) -> Option<Backup> {
        if !is_name(name) {
            return None;
        }
        let content = fs::read(self.path(name)).ok()?;
        serde_json::from_slice(&content).ok()
    }
}
