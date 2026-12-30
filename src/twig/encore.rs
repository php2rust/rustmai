//! The tags of `symfony/webpack-encore-bundle` (MIT) for the files that
//! Webpack made: `entrypoints.json` and `Asset/TagRenderer.php`.

use std::collections::HashSet;
use std::fmt::Write as _;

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
}

impl Entrypoints {
    /// The entry points of a parsed `entrypoints.json`.
    pub const fn new(document: Map<String, Json>) -> Self {
        Self { document }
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
        let mut tags = String::new();
        for file in files.into_iter().flatten().filter_map(Json::as_str) {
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
