//! `Reminder/Memory.php`: what is already sent, in a file in the directory for
//! the data. Only one run at a time has it.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::Path;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use serde::{Deserialize, Serialize};

const FILE: &str = "whatsapp-reminders.json";
/// A message that was refused is tried again this many times in all, once in
/// each run.
const TRIES: i64 = 3;
/// In seconds.
const LIFETIME: i64 = 30 * 86400;

/// What happened with a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Sent,
    /// It did not leave, so it may be tried again.
    Refused,
    /// The connection broke after the message was given to the server. Trying
    /// again could send it twice.
    Unknown,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Attempts {
    tries: i64,
    last: i64,
}

/// The open file.
pub(crate) struct Memory {
    file: File,
    kept: BTreeMap<String, Attempts>,
}

fn now() -> i64 {
    DateTimeImmutable::now().get_timestamp()
}

impl Memory {
    /// `open()`: none when another run is still at work.
    pub(crate) fn open(directory: &Path) -> io::Result<Option<Self>> {
        let mut options = File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        let mut file = options.open(directory.join(FILE))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let mut content = Vec::new();
        file.read_to_end(&mut content)?;
        let kept: BTreeMap<String, Attempts> = serde_json::from_slice(&content).unwrap_or_default();
        let oldest = now() - LIFETIME;
        let kept = kept.into_iter().filter(|(_, one)| one.last > oldest);
        Ok(Some(Self {
            file,
            kept: kept.collect(),
        }))
    }

    pub(crate) fn is_done(&self, key: &str) -> bool {
        self.kept.get(key).is_some_and(|one| one.tries >= TRIES)
    }

    /// `note($key, $outcome)`: writes the file after each message, so that a
    /// run that is stopped in the middle does not send again.
    pub(crate) fn note(&mut self, key: &str, outcome: Outcome) -> io::Result<()> {
        let before = self.kept.get(key).map_or(0, |one| one.tries);
        let tries = if outcome == Outcome::Refused {
            before + 1
        } else {
            TRIES
        };
        let attempts = Attempts { tries, last: now() };
        self.kept.insert(key.to_owned(), attempts);
        let content = serde_json::to_vec_pretty(&self.kept)?;
        self.file.rewind()?;
        self.file.set_len(0)?;
        self.file.write_all(&content)
    }
}
