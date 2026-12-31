//! `Odt/TemplateLibrary.php`, `Odt/OdtTemplate.php`, `Odt/TemplateKind.php` and
//! `Export/ExportTemplateFinder.php`: the templates in the directories for
//! exports and for invoices.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use kimai_rs::export::document_directories;
use kimai_rs::export::filename::transliterated;
use kimai_rs::invoice::document;
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};

use crate::document::{EXTENSION, is_text_document};

/// The largest number of letters of a name without the extension.
const MAX_NAME_LENGTH: usize = 50;

/// `TemplateKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateKind {
    Export,
    Invoice,
}

impl TemplateKind {
    pub(crate) const ALL: [Self; 2] = [Self::Export, Self::Invoice];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Export => "export",
            Self::Invoice => "invoice",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Export => "odt.kind.export",
            Self::Invoice => "odt.kind.invoice",
        }
    }
}

/// `OdtTemplate`.
#[derive(Debug, Clone)]
pub(crate) struct OdtTemplate {
    pub(crate) kind: TemplateKind,
    pub(crate) path: PathBuf,
    /// The name of the invoice template that uses the document, or no text.
    pub(crate) used_by: String,
    /// The token of the link that deletes the template.
    pub(crate) token: String,
}

impl OdtTemplate {
    pub(crate) fn file_name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// `getLastChange()`.
    fn last_change(&self) -> i64 {
        let time = fs::metadata(&self.path).and_then(|file| file.modified());
        let time = time
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        time.map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(i64::MAX))
    }
}

impl PhpObject for OdtTemplate {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\OdtTemplatesBundle\\Odt\\OdtTemplate"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        let names = ["getFileName", "getKind", "getLastChange", "getUsedBy"];
        names.map(str::to_owned).into()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        Some(Ok(match name {
            "getFileName" => self.file_name().into(),
            "getKind" => {
                let class = "KimaiPlugin\\OdtTemplatesBundle\\Odt\\TemplateKind";
                view_object(class, [("getLabel", self.kind.label().into())])
            }
            "getLastChange" => self.last_change().into(),
            "getUsedBy" => self.used_by.as_str().into(),
            _ => return None,
        }))
    }
}

/// `ExportTemplateFinder::findAll()`: the first directory with a name wins.
pub(crate) fn export_templates() -> Vec<PathBuf> {
    let mut templates: BTreeMap<OsString, PathBuf> = BTreeMap::new();
    for directory in document_directories() {
        for file in fs::read_dir(directory).into_iter().flatten().flatten() {
            let name = file.file_name();
            let is_hidden = name.as_encoded_bytes().starts_with(b".");
            let path = file.path();
            if !is_hidden
                && path
                    .extension()
                    .is_some_and(|extension| extension == EXTENSION)
            {
                templates.entry(name).or_insert(path);
            }
        }
    }
    templates.into_values().collect()
}

/// `fileNameFor($clientName)`: a name with only the letters, the digits and the
/// signs that a link can have; `None` if nothing is left.
pub(crate) fn file_name_for(original: &str) -> Result<Option<String>, Thrown> {
    let name = original.rsplit(['/', '\\']).next().unwrap_or_default();
    let end = name.len().saturating_sub(EXTENSION.len() + 1);
    let has_end = name
        .get(end..)
        .is_some_and(|end| end.eq_ignore_ascii_case(".odt"));
    let name = if has_end { &name[..end] } else { name };
    let mut stored = String::new();
    for letter in transliterated(name)?.chars() {
        if letter.is_ascii_whitespace() || "-.\u{b}".contains(letter) {
            if !stored.ends_with('-') {
                stored.push('-');
            }
        } else if letter.is_ascii_alphanumeric() || letter == '_' {
            stored.push(letter);
        }
    }
    let mut stored = stored.trim_matches(['-', '_']).to_owned();
    stored.truncate(MAX_NAME_LENGTH);
    Ok((!stored.is_empty()).then(|| format!("{stored}.{EXTENSION}")))
}

fn has_extension(name: &str) -> bool {
    let extension = Path::new(name).extension();
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// `TemplateLibrary`.
pub(crate) struct Library<'a> {
    /// The directory for the uploaded documents of invoices.
    pub(crate) invoices: &'a Path,
    /// The names of the invoice templates and of their documents.
    pub(crate) uses: Vec<(String, String)>,
    pub(crate) token: String,
}

impl Library<'_> {
    /// `findAll()`: the templates for exports, and then those for invoices.
    pub(crate) fn templates(&self) -> Vec<OdtTemplate> {
        let template = |kind, path, used_by| OdtTemplate {
            kind,
            path,
            used_by,
            token: self.token.clone(),
        };
        let exports = export_templates().into_iter();
        let exports = exports.map(|path| template(TemplateKind::Export, path, String::new()));
        let documents = document::custom(self.invoices);
        let invoices = documents.iter().filter(|known| has_extension(&known.name));
        let invoices = invoices.filter_map(|document| {
            // The last template counts, as in the original.
            let mut uses = self.uses.iter().rev();
            let used_by = uses.find(|(_, id)| id == document.id());
            let used_by = used_by.map_or_default(|(name, _)| name.clone());
            let path = document.path()?.to_owned();
            Some(template(TemplateKind::Invoice, path, used_by))
        });
        exports.chain(invoices).collect()
    }

    /// `find($kind, $fileName)`.
    pub(crate) fn find(&self, kind: TemplateKind, name: &str) -> Option<OdtTemplate> {
        let mut templates = self.templates().into_iter();
        templates.find(|template| template.kind == kind && template.file_name() == name)
    }

    /// `getDirectory($kind)`: the directory for new templates.
    pub(crate) fn directory(&self, kind: TemplateKind) -> PathBuf {
        match kind {
            TemplateKind::Export => document_directories().pop().unwrap_or_default(),
            TemplateKind::Invoice => self.invoices.to_owned(),
        }
    }

    /// `findProblem()`: the message for a file that is not permitted.
    pub(crate) fn problem(
        &self,
        (original, content): (&str, &[u8]),
        kind: TemplateKind,
        name: Option<&str>,
        replaces: bool,
    ) -> Option<&'static str> {
        if !has_extension(original) || !is_text_document(content) {
            return Some("odt.error.type");
        }
        let Some(name) = name else {
            return Some("odt.error.name");
        };
        if !replaces && self.directory(kind).join(name).is_file() {
            return Some("odt.error.exists");
        }
        let documents = document::all(self.invoices);
        let id = name.split('.').next().unwrap_or_default();
        let is_taken = documents
            .iter()
            .any(|document| document.id() == id && document.name != name);
        (kind == TemplateKind::Invoice && is_taken).then_some("odt.error.taken")
    }
}
