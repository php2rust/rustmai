//! `src/Repository/InvoiceDocumentRepository.php` and
//! `src/Model/InvoiceDocument.php`: the files from which invoices are made.

use std::fs;
use std::path::{Path, PathBuf};

use php2rs_compatibility_tools::value::Thrown;

/// The documents of this program, by their file names.
const BUILT_IN: [&str; 4] = [
    "default.pdf.twig",
    "invoice.html.twig",
    "service-date.pdf.twig",
    "timesheet.html.twig",
];
/// The directory of their templates.
const TEMPLATE_DIRECTORY: &str = "invoice/renderer";

/// How a document becomes an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Html,
    Pdf,
    Word,
    Workbook,
}

/// `InvoiceDocument`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// The file name.
    pub name: String,
    /// The file that a user has uploaded; `None` for a document of this
    /// program.
    pub path: Option<PathBuf>,
}

impl Document {
    /// `getId()`: the file name without its extensions.
    pub fn id(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }

    /// `getFileExtension()`.
    pub fn extension(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or_default()
    }

    /// The name of the template of this program.
    pub fn template(&self) -> String {
        format!("{TEMPLATE_DIRECTORY}/{}", self.name)
    }

    /// `supports($document)` of the renderers; `None` if no renderer can use
    /// the file. The templates are compiled into this program, so it cannot
    /// use a Twig file of a user.
    pub fn renderer(&self) -> Option<Renderer> {
        let name = self.name.to_lowercase();
        if self.path.is_none() {
            let is_pdf = name.contains(".pdf.twig");
            return Some(if is_pdf {
                Renderer::Pdf
            } else {
                Renderer::Html
            });
        }
        if name.contains(".docx") {
            Some(Renderer::Word)
        } else if name.contains(".xlsx") {
            Some(Renderer::Workbook)
        } else {
            None
        }
    }

    /// The content of an uploaded file.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn content(&self) -> Result<Vec<u8>, Thrown> {
        let missing = || {
            let message = format!(
                "Invoice template got deleted from filesystem: {}",
                self.name
            );
            Thrown::new("Exception", message, 0)
        };
        let path = self.path.as_ref().ok_or_else(missing)?;
        fs::read(path).map_err(|_| missing())
    }
}

/// `findCustom()`: the uploaded documents, by their names.
pub fn uploaded(directory: &Path) -> Vec<Document> {
    let files = fs::read_dir(directory).into_iter().flatten().flatten();
    let mut documents: Vec<_> = files
        .filter(|file| file.path().is_file())
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let is_document = name.contains('.') && !name.starts_with('.');
            is_document.then(|| Document {
                name,
                path: Some(file.path()),
            })
        })
        .collect();
    documents.sort_by(|a, b| a.name.cmp(&b.name));
    documents.dedup_by(|next, first| next.id() == first.id());
    documents
}

/// `findBuiltIn()`.
pub fn built_in() -> impl Iterator<Item = Document> {
    BUILT_IN.into_iter().map(|name| Document {
        name: name.to_owned(),
        path: None,
    })
}

/// `findAll()`: an uploaded document replaces that of this program with the
/// same name.
pub fn all(directory: &Path) -> Vec<Document> {
    let mut documents = uploaded(directory);
    for document in built_in() {
        if documents.iter().all(|known| known.id() != document.id()) {
            documents.push(document);
        }
    }
    documents
}

/// `findByName($name)`.
pub fn find(directory: &Path, id: &str) -> Option<Document> {
    all(directory).into_iter().find(|known| known.id() == id)
}
