//! `Domain/Dates.php`: the file with what the plugin knows.

use std::fs::{self, File};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use kimai_rs::mail::exception;
use php2rs_compatibility_tools::value::Thrown;
use serde::de::DeserializeOwned;
use serde::ser::SerializeMap as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;
use serde_json::ser::PrettyFormatter;

use crate::registry::Servers;

const FILE: &str = "customer-domains.json";

/// What a registry said about a domain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Domain {
    pub(crate) expires: Option<i64>,
    pub(crate) note: String,
    pub(crate) checked: i64,
}

/// The domain of an address, and when its certificate expires.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub(crate) domain: Option<String>,
    pub(crate) expires: Option<i64>,
    pub(crate) checked: i64,
}

/// The date of the last mail about something.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Told {
    pub(crate) expires: i64,
    pub(crate) stage: i64,
}

/// The content of the file, which is also that of the original.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    #[serde(serialize_with = "write_map", deserialize_with = "read_map")]
    pub(crate) domains: IndexMap<String, Domain>,
    #[serde(serialize_with = "write_map", deserialize_with = "read_map")]
    pub(crate) addresses: IndexMap<String, Seen>,
    #[serde(serialize_with = "write_map", deserialize_with = "read_map")]
    pub(crate) told: IndexMap<String, Told>,
    #[serde(serialize_with = "write_map", deserialize_with = "read_map")]
    pub(crate) servers: Servers,
    /// When the list of the servers was read.
    pub(crate) listed: i64,
}

/// PHP writes an empty map as `[]`.
fn write_map<T: Serialize, S: Serializer>(
    map: &IndexMap<String, T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if map.is_empty() {
        return serializer.collect_seq(std::iter::empty::<()>());
    }
    let mut entries = serializer.serialize_map(Some(map.len()))?;
    for (name, value) in map {
        entries.serialize_entry(name, value)?;
    }
    entries.end()
}

/// The entries that are complete.
fn read_map<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<IndexMap<String, T>, D::Error> {
    let Json::Object(entries) = Json::deserialize(deserializer)? else {
        return Ok(IndexMap::new());
    };
    let entries = entries.into_iter();
    let read = |(name, value)| Some((name, serde_json::from_value(value).ok()?));
    Ok(entries.filter_map(read).collect())
}

/// The file in the directory for data.
pub(crate) struct Dates(PathBuf);

impl Dates {
    pub(crate) fn new(directory: &Path) -> Self {
        Self(directory.join(FILE))
    }

    /// `all()`: nothing is known without a file.
    pub(crate) fn all(&self) -> Kept {
        let text = fs::read(&self.0).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// `change($change)`: changes the file as it is at that moment, so that
    /// the daily command and a person who presses the button do not erase each
    /// other's work.
    pub(crate) fn change(&self, change: impl FnOnce(&mut Kept)) -> Result<(), Thrown> {
        let file = || {
            let mut options = File::options();
            options.read(true).write(true).create(true).truncate(false);
            let file = options.open(&self.0)?;
            file.lock()?;
            io::Result::Ok(file)
        };
        let file = file().map_err(|error| {
            tracing::error!("{}: {error}", self.0.display());
            exception(format!(
                "The file {FILE} in the data directory cannot be written."
            ))
        })?;
        // The lock ends with the file.
        write(file, change).map_err(exception)
    }
}

fn write(mut file: File, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
    let mut text = Vec::new();
    file.read_to_end(&mut text)?;
    let mut kept = serde_json::from_slice(&text).unwrap_or_default();
    change(&mut kept);
    let mut text = Vec::new();
    let formatter = PrettyFormatter::with_indent(b"    ");
    kept.serialize(&mut serde_json::Serializer::with_formatter(
        &mut text, formatter,
    ))?;
    file.rewind()?;
    file.set_len(0)?;
    file.write_all(&text)
}
