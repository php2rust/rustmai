//! `src/Repository/InvoiceDocumentRepository.php` and
//! `src/Model/InvoiceDocument.php`: the files from which invoices are made.

use std::path::{Path, PathBuf};
use std::{fmt, fs};

use php2rs_compatibility_tools::value::{PhpArray, Thrown};

use crate::plugin::plugins;
use crate::settings;

/// The documents of this program, by their file names.
const BUILT_IN: [&str; 4] = [
    "timesheet.html.twig",
    "invoice.html.twig",
    "service-date.pdf.twig",
    "default.pdf.twig",
];
/// The directory of their templates.
const TEMPLATE_DIRECTORY: &str = "invoice/renderer";

/// `RendererInterface`: a plugin that fills another kind of document.
pub trait OwnRenderer: Sync {
    /// The end of the names of the documents and of the invoices, in lower case
    /// and without a dot.
    fn extension(&self) -> &'static str;

    /// The group of the documents in the form for a template.
    fn group(&self) -> &'static str;

    /// The value of the header `Content-Type`.
    fn content_type(&self) -> &'static str;

    /// `render($document, $model)`: the document with the values of the invoice
    /// and of its lines.
    ///
    /// # Errors
    ///
    /// The document is not valid.
    fn render(
        &self,
        document: &[u8],
        values: &PhpArray,
        lines: &[PhpArray],
    ) -> Result<Vec<u8>, Thrown>;
}

/// The renderer of a plugin in [`Renderer`].
#[derive(Clone, Copy)]
pub struct OwnKind(pub &'static dyn OwnRenderer);

impl fmt::Debug for OwnKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OwnKind").field(&self.0.extension()).finish()
    }
}

impl PartialEq for OwnKind {
    fn eq(&self, other: &Self) -> bool {
        self.0.extension() == other.0.extension()
    }
}

impl Eq for OwnKind {}

/// How a document becomes an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Html,
    Pdf,
    Word,
    Workbook,
    OpenWorkbook,
    /// The renderer of a plugin.
    Own(OwnKind),
}

/// Where a document comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    /// A template of this program.
    BuiltIn,
    /// A file that a user has uploaded, or one in a directory of the settings.
    File(PathBuf),
    /// A template of a plugin, with its name for Twig and its text.
    Plugin {
        template: &'static str,
        text: &'static str,
    },
}

/// `InvoiceDocument`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// The file name.
    pub name: String,
    source: Source,
}

impl Document {
    /// A template that a plugin has in its `templates` directory. `template` is
    /// its name for Twig, such as `@Example/invoice/simple.pdf.twig`, and `text`
    /// is the file, which an administrator can download.
    pub fn plugin(name: &str, template: &'static str, text: &'static str) -> Self {
        Self {
            name: name.to_owned(),
            source: Source::Plugin { template, text },
        }
    }

    /// `getId()`: the file name without its extensions.
    pub fn id(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }

    /// `getFileExtension()`.
    pub fn extension(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or_default()
    }

    /// The name of the template for Twig.
    pub fn template(&self) -> String {
        match self.source {
            Source::Plugin { template, .. } => template.to_owned(),
            _ => format!("{TEMPLATE_DIRECTORY}/{}", self.name),
        }
    }

    /// `getFilename()`: the file, if there is one.
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            Source::File(path) => Some(path),
            _ => None,
        }
    }

    /// `supports($document)` of the renderers; `None` if no renderer can use
    /// the file. The templates are compiled into this program, so it cannot
    /// use a Twig file of a user.
    pub fn renderer(&self) -> Option<Renderer> {
        let name = self.name.to_lowercase();
        if !matches!(self.source, Source::File(_)) {
            let is_pdf = name.contains(".pdf.twig");
            return Some(if is_pdf {
                Renderer::Pdf
            } else {
                Renderer::Html
            });
        }
        let mut own = plugins()
            .iter()
            .flat_map(|plugin| plugin.invoice_renderers());
        let extension = self.extension().to_lowercase();
        if let Some(own) = own.find(|own| own.extension() == extension) {
            Some(Renderer::Own(OwnKind(*own)))
        } else if name.contains(".docx") {
            Some(Renderer::Word)
        } else if name.contains(".xlsx") {
            Some(Renderer::Workbook)
        } else if name.contains(".ods") {
            Some(Renderer::OpenWorkbook)
        } else {
            None
        }
    }

    /// The content of the file; `None` for a template of this program.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn content(&self) -> Result<Option<Vec<u8>>, Thrown> {
        let missing = |_| {
            let message = format!(
                "Invoice template got deleted from filesystem: {}",
                self.name
            );
            Thrown::new("Exception", message, 0)
        };
        match &self.source {
            Source::BuiltIn => Ok(None),
            Source::File(path) => fs::read(path).map(Some).map_err(missing),
            Source::Plugin { text, .. } => Ok(Some(text.as_bytes().to_vec())),
        }
    }
}

/// The files of a directory, by their names.
fn files(directory: &Path) -> Vec<Document> {
    let files = fs::read_dir(directory).into_iter().flatten().flatten();
    let mut documents: Vec<_> = files
        .filter(|file| file.path().is_file())
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let is_document = name.contains('.') && !name.starts_with('.');
            is_document.then(|| Document {
                name,
                source: Source::File(file.path()),
            })
        })
        .collect();
    documents.sort_by(|a, b| a.name.cmp(&b.name));
    documents
}

/// Adds the documents whose id is not known yet: the first one wins.
fn add(documents: &mut Vec<Document>, more: impl IntoIterator<Item = Document>) {
    for document in more {
        if documents.iter().all(|known| known.id() != document.id()) {
            documents.push(document);
        }
    }
}

/// `findCustom()`: the documents of the plugins, of the directories in the
/// settings and of the directory for uploads.
pub fn custom(uploads: &Path) -> Vec<Document> {
    let mut documents = Vec::new();
    for plugin in plugins() {
        add(&mut documents, plugin.invoice_documents());
    }
    let settings = settings::current();
    let directories = settings.map_or(&[][..], |settings| &settings.invoice_documents);
    for directory in directories {
        add(&mut documents, files(directory));
    }
    add(&mut documents, files(uploads));
    documents
}

/// `findBuiltIn()`.
pub fn built_in() -> impl Iterator<Item = Document> {
    BUILT_IN.into_iter().map(|name| Document {
        name: name.to_owned(),
        source: Source::BuiltIn,
    })
}

/// `findAll()`: a custom document replaces that of this program with the same
/// name.
pub fn all(uploads: &Path) -> Vec<Document> {
    let mut documents = custom(uploads);
    add(&mut documents, built_in());
    documents
}

/// `findByName($name)`.
pub fn find(uploads: &Path, id: &str) -> Option<Document> {
    all(uploads).into_iter().find(|known| known.id() == id)
}

/// The name of a file that a user uploads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentName<'a> {
    /// The name in the browser of the user.
    original: &'a str,
    extension: &'static str,
}

impl<'a> DocumentName<'a> {
    /// The extensions that a renderer can use.
    pub const EXTENSIONS: [&'static str; 3] = [".docx", ".xlsx", ".ods"];
    /// The largest number of characters without the extension.
    pub const MAX_LENGTH: usize = 20;

    /// The parts of a name, or `None` if it has another extension.
    pub fn parse(original: &'a str) -> Option<Self> {
        let mut extensions = Self::EXTENSIONS.into_iter();
        let extension = extensions.find(|extension| original.ends_with(extension))?;
        Some(Self {
            original,
            extension,
        })
    }

    /// The name without its extension.
    fn stem(&self) -> String {
        self.original.replace(self.extension, "")
    }

    /// If the file can keep its name.
    pub fn has_permitted_characters(&self) -> bool {
        let is_permitted = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
        self.stem().chars().all(is_permitted)
    }

    /// If the name has more characters than a template can store.
    pub fn is_too_long(&self) -> bool {
        self.stem().chars().count() > Self::MAX_LENGTH
    }

    /// The name of the stored file, or `None` if the name breaks a rule.
    pub fn stored(&self) -> Option<String> {
        let stem = self.stem().to_ascii_lowercase();
        let is_valid = self.has_permitted_characters() && !self.is_too_long() && !stem.is_empty();
        is_valid.then(|| format!("{stem}{}", self.extension))
    }
}
