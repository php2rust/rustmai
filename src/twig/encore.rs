//! The tags of `symfony/webpack-encore-bundle` (MIT) for the files that
//! Webpack made: `entrypoints.json` and `Asset/TagRenderer.php`.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value as Json};

/// The kind of a file of an entry point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Script,
    Style,
}

/// `entrypoints.json`.
#[derive(Debug, Clone, Default)]
pub struct Entrypoints {
    document: Map<String, Json>,
    /// The folder with the files.
    folder: PathBuf,
}

impl Entrypoints {
    /// The entry points of a parsed `entrypoints.json`, for the files in a
    /// folder.
    pub const fn new(document: Map<String, Json>, folder: PathBuf) -> Self {
        Self { document, folder }
    }

    /// The files of one kind of an entry point.
    fn files(&self, entry: &str, kind: FileKind) -> Result<impl Iterator<Item = &str>, String> {
        let entry_files = self
            .document
            .get("entrypoints")
            .and_then(|entries| entries.get(entry))
            .ok_or_else(|| {
                format!("Could not find the entry \"{entry}\" in \"entrypoints.json\".")
            })?;
        let name = match kind {
            FileKind::Script => "js",
            FileKind::Style => "css",
        };
        let files = entry_files.get(name).and_then(Json::as_array);
        Ok(files.into_iter().flatten().filter_map(Json::as_str))
    }

    /// The text of the style sheets of an entry point.
    ///
    /// # Errors
    ///
    /// The entry point does not exist, or a file cannot be read.
    pub fn style_source(&self, entry: &str) -> Result<String, String> {
        self.files(entry, FileKind::Style)?
            .map(|file| {
                let path = self.folder.join(file.trim_start_matches('/'));
                fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
            })
            .collect()
    }

    /// The tags of an entry point. A file that is in `rendered` has a tag on
    /// the page already and gets no second one.
    ///
    /// # Errors
    ///
    /// The entry point does not exist.
    pub fn tags(
        &self,
        entry: &str,
        kind: FileKind,
        rendered: &mut HashSet<String>,
    ) -> Result<String, String> {
        let mut tags = String::new();
        for file in self.files(entry, kind)? {
            if !rendered.insert(file.to_owned()) {
                continue;
            }
            let integrity = self
                .document
                .get("integrity")
                .and_then(|hashes| hashes.get(file))
                .and_then(Json::as_str)
                .map_or_default(|hash| format!(" integrity=\"{}\"", escape(hash)));
            let file = escape(file);
            let written = match kind {
                FileKind::Script => write!(tags, "<script src=\"{file}\"{integrity}></script>"),
                FileKind::Style => {
                    write!(tags, "<link rel=\"stylesheet\" href=\"{file}\"{integrity}>")
                }
            };
            written.map_err(|error| error.to_string())?;
        }
        Ok(tags)
    }
}

/// `htmlentities()` for the ASCII text of paths and hashes.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}
