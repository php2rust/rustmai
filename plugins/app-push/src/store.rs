//! `Push/EndpointStore.php`: a file with the endpoints of each user, in the
//! directory of the data.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DIRECTORY: &str = "app-push/endpoints";
/// A new endpoint replaces the oldest one after this number.
const MAX: usize = 10;

/// The address that the app of a phone got from its push server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Endpoint {
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub registered: String,
}

/// The endpoints of one user.
pub(crate) struct EndpointStore(PathBuf);

impl EndpointStore {
    pub(crate) fn new(data: &Path, user: i64) -> Self {
        Self(data.join(DIRECTORY).join(format!("{user}.json")))
    }

    /// `all($userId)`: the entries of the file that have an address.
    pub(crate) fn all(&self) -> Vec<Endpoint> {
        let content = fs::read(&self.0).unwrap_or_default();
        let entries: Vec<Value> = serde_json::from_slice(&content).unwrap_or_default();
        let entries = entries.into_iter();
        entries
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect()
    }

    /// `add($userId, $url, $name)`.
    pub(crate) fn add(&self, url: &str, name: &str) -> io::Result<()> {
        self.change(|endpoints| {
            endpoints.retain(|endpoint| endpoint.url != url);
            endpoints.push(Endpoint {
                url: url.to_owned(),
                name: name.to_owned(),
                registered: DateTimeImmutable::now().format("c"),
            });
            let surplus = endpoints.len().saturating_sub(MAX);
            endpoints.drain(..surplus);
        })
    }

    /// `remove($userId, $url)`: if the endpoint was there.
    pub(crate) fn remove(&self, url: &str) -> io::Result<bool> {
        let mut is_known = false;
        self.change(|endpoints| {
            let count = endpoints.len();
            endpoints.retain(|endpoint| endpoint.url != url);
            is_known = endpoints.len() != count;
        })?;
        Ok(is_known)
    }

    /// `change($userId, $change)`: two requests cannot change the file at the
    /// same time.
    fn change(&self, change: impl FnOnce(&mut Vec<Endpoint>)) -> io::Result<()> {
        if let Some(directory) = self.0.parent() {
            fs::create_dir_all(directory)?;
        }
        let lock = File::create(self.0.with_extension("json.lock"))?;
        lock.lock()?;
        let mut endpoints = self.all();
        change(&mut endpoints);
        if !endpoints.is_empty() {
            return fs::write(&self.0, serde_json::to_vec_pretty(&endpoints)?);
        }
        match fs::remove_file(&self.0) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
