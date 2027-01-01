//! `src/Export/ServiceExport.php`: the formats in which a user can get a
//! list, and the templates that an administrator stores for them.

mod cell;
pub mod columns;
pub mod csv;
pub mod entity;
pub mod filename;
pub mod format;
pub mod html;
pub mod pdf;
pub mod project_report;
pub mod summary;
pub mod template;
pub mod xlsx;

use std::path::PathBuf;
use std::sync::Arc;
use std::{env, fmt, iter};

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use serde_json::{Map, Value as Json};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

pub use self::cell::Cell;
use self::columns::Column;
use crate::controller::timesheet_export::file_name;
use crate::doctrine::RequestDatabase;
use crate::plugin::{Plugin, plugins};
use crate::repository::query::TimesheetQuery;
use crate::services::Services;
use crate::timesheet::record::Timesheet;
use crate::user::User;
use crate::{json, locales, settings};

/// `getMaximumResults($query)`: the most records of an export, if a plugin sets
/// a limit.
pub fn maximum() -> Option<i64> {
    let mut plugins = plugins().iter().rev();
    plugins.find_map(|plugin| plugin.maximum_export_items())
}

/// Checks the limit of the plugins for the records of an export.
///
/// # Errors
///
/// The export has more records than a plugin permits.
pub fn check_number(records: usize) -> Result<(), Thrown> {
    match maximum() {
        Some(limit) if usize::try_from(limit).is_ok_and(|limit| records > limit) => {
            let text = format!(
                "Limit reached! Found more than the allowed maximum of {limit} items for export."
            );
            Err(Thrown::new("TooManyItemsExportException", text, 0))
        }
        _ => Ok(()),
    }
}

/// A file that a spreadsheet program can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Csv,
    Xlsx,
}

impl FileFormat {
    /// The end of the name of the file.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }

    /// The value of the header `Content-Type`.
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        }
    }
}

/// `TemplateInterface`: what a file shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// The names of the columns. A name that is not known gives no column.
    pub columns: Vec<String>,
    /// The locale of the titles; `None` is that of the request.
    pub locale: Option<String>,
    /// The option `separator`, for a CSV file.
    pub separator: u8,
}

impl Default for Template {
    /// `DefaultTemplate`.
    fn default() -> Self {
        Self {
            columns: columns::DEFAULT.map(str::to_owned).to_vec(),
            locale: Some(locales::DEFAULT.to_owned()),
            separator: b',',
        }
    }
}

/// The template of the PDF file with the own records.
const TIMESHEET_PDF: &str = "export/renderer/timesheet.pdf.twig";

/// `getOptions()` of a stored template.
pub type Options = Map<String, Json>;

/// What an exporter makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A page that the browser prints.
    Print,
    /// A PDF file from one of the ported templates.
    Pdf(&'static str),
    /// A PDF file with the columns of a stored template.
    PdfTable(Template, Options),
    Spreadsheet(FileFormat, Template),
    /// A format of a plugin.
    Own(OwnKind),
}

/// The records that a format of a plugin gets.
pub struct OwnExport<'a> {
    pub services: &'a Services,
    pub request: &'a RequestHandle,
    pub user: &'a User,
    /// What the user searches for.
    pub query: &'a TimesheetQuery,
    /// The search for a template.
    pub view: &'a Value,
    pub records: &'a [Timesheet],
}

impl OwnExport<'_> {
    /// `ExportFilename`: the name of the file without its extension.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn file_name(&self) -> Result<String, Thrown> {
        file_name(self.services, self.query)
    }
}

/// The directory for the documents when `EXPORT_DOCUMENT_DIR` is not set.
const DEFAULT_DOCUMENT_DIRECTORY: &str = "var/export";

/// The directories with the documents for exports, from which plugins can make
/// files. The first ones are those of the settings, and the last one is for
/// uploads.
pub fn document_directories() -> Vec<PathBuf> {
    let settings = settings::current();
    let directories = settings.map_or(&[][..], |settings| &settings.export_documents);
    let uploads = env::var_os("EXPORT_DOCUMENT_DIR").filter(|directory| !directory.is_empty());
    let uploads = uploads.map_or_else(|| DEFAULT_DOCUMENT_DIRECTORY.into(), PathBuf::from);
    directories
        .iter()
        .cloned()
        .chain(iter::once(uploads))
        .collect()
}

/// `TimesheetExportInterface` and `ExportRendererInterface`: a format that a
/// plugin makes.
pub trait OwnExporter: Send + Sync {
    /// `getId()`.
    fn id(&self) -> String;

    /// `getTitle()`.
    fn title(&self) -> String;

    /// `getType()`: the group of the buttons, such as `html` or `pdf`.
    fn group(&self) -> &'static str;

    /// `render($exportItems, $query)`.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn render(&self, _: &OwnExport<'_>) -> Result<Response, Throwable>;
}

/// The format of a plugin in [`Kind`].
#[derive(Clone)]
pub struct OwnKind(pub Arc<dyn OwnExporter>);

impl fmt::Debug for OwnKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OwnKind").field(&self.0.id()).finish()
    }
}

impl PartialEq for OwnKind {
    fn eq(&self, other: &Self) -> bool {
        self.0.id() == other.0.id()
    }
}

impl Eq for OwnKind {}

/// A format in which a user can get a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exporter {
    pub id: String,
    /// The title, or the message with the title.
    pub title: String,
    /// `isInternal()`: a user can change the template of this format.
    pub is_stored: bool,
    pub kind: Kind,
}

impl Exporter {
    /// An exporter that is always there. Its id is also its title.
    fn built_in(id: &str, kind: Kind) -> Self {
        Self {
            id: id.to_owned(),
            title: id.to_owned(),
            is_stored: false,
            kind,
        }
    }

    /// `getColumns()` of `DefaultTemplate`: a user can want numbers in place
    /// of the hours and the minutes. A stored template has its own choice.
    #[must_use]
    pub fn for_user(mut self, user: &User) -> Self {
        if let Kind::Spreadsheet(_, template) = &mut self.kind
            && !self.is_stored
            && user.exports_decimal()
        {
            for column in &mut template.columns {
                if column == "duration" {
                    "duration_decimal".clone_into(column);
                }
            }
        }
        self
    }

    /// `getType()`: the group of the buttons.
    pub fn group(&self) -> &'static str {
        match &self.kind {
            Kind::Print => "html",
            Kind::Pdf(_) | Kind::PdfTable(..) => "pdf",
            Kind::Spreadsheet(format, _) => format.extension(),
            Kind::Own(own) => own.0.group(),
        }
    }

    /// `createTemplateFromExportTemplate($template)`, or `None` for a
    /// template of an unknown type. Without `all`, it is also `None` for a
    /// template that not all users can use.
    fn stored(row: &PhpArray, all: bool) -> Option<Self> {
        let optional = |name: &str| {
            let value = row.get(&Key::from(name)).filter(|value| !value.is_null());
            let text = value.and_then(Value::to_php_string);
            text.map(|text| text.to_string_lossy().into_owned())
        };
        let text = |name: &str| optional(name).unwrap_or_default();
        let options = json::object(&text("options")).unwrap_or_default();
        if !all && options.get("user_access").and_then(Json::as_bool) != Some(true) {
            return None;
        }
        let has_semicolon = options.get("separator").and_then(Json::as_str) == Some(";");
        let template = Template {
            columns: serde_json::from_str(&text("columns")).unwrap_or_default(),
            locale: optional("language"),
            separator: if has_semicolon { b';' } else { b',' },
        };
        let kind = match text("renderer").as_str() {
            "csv" => Kind::Spreadsheet(FileFormat::Csv, template),
            "xlsx" => Kind::Spreadsheet(FileFormat::Xlsx, template),
            "pdf" => Kind::PdfTable(template, options),
            _ => return None,
        };
        Some(Self {
            id: text("id"),
            title: text("title"),
            is_stored: true,
            kind,
        })
    }
}

/// The templates that are stored. Without the permission for the export page,
/// a user can use only some of them.
fn stored(database: &RequestDatabase, all: bool) -> Result<Vec<Exporter>, Thrown> {
    let sql = "SELECT id, title, renderer, language, columns, options FROM kimai2_export_templates";
    let rows = database.rows(sql, &PhpArray::new())?;
    let exporters = rows.iter().filter_map(|row| Exporter::stored(row, all));
    Ok(exporters.collect())
}

/// A spreadsheet with the columns that are always there, and those of plugins.
fn spreadsheet(format: FileFormat) -> Result<Exporter, Thrown> {
    let mut template = Template::default();
    let own = columns::own_columns()?.into_iter();
    template.columns.extend(own.map(|column| column.id));
    let kind = Kind::Spreadsheet(format, template);
    Ok(Exporter::built_in(format.extension(), kind))
}

/// The formats of the plugins.
fn own(
    formats: impl Fn(&dyn Plugin) -> Vec<Arc<dyn OwnExporter>>,
) -> impl Iterator<Item = Exporter> {
    let formats = plugins().iter().flat_map(move |plugin| formats(&**plugin));
    formats.map(|format| Exporter {
        title: format.title(),
        ..Exporter::built_in(&format.id(), Kind::Own(OwnKind(format)))
    })
}

/// `getTimesheetExporter()`: the formats for a list of time records.
///
/// # Errors
///
/// What the database reports.
pub fn timesheet_exporters(database: &RequestDatabase) -> Result<Vec<Exporter>, Thrown> {
    let mut exporters = Vec::from_iter(own(|plugin| plugin.timesheet_exporters()));
    exporters.extend([
        Exporter::built_in("pdf", Kind::Pdf(TIMESHEET_PDF)),
        spreadsheet(FileFormat::Xlsx)?,
        spreadsheet(FileFormat::Csv)?,
        Exporter::built_in("print", Kind::Print),
    ]);
    exporters.extend(stored(database, false)?);
    Ok(exporters)
}

/// `getRenderer()`: the formats of the export page.
///
/// # Errors
///
/// What the database reports.
pub fn renderers(database: &RequestDatabase) -> Result<Vec<Exporter>, Thrown> {
    let mut exporters = Vec::from_iter(own(|plugin| plugin.exporters()));
    exporters.extend([
        spreadsheet(FileFormat::Csv)?,
        spreadsheet(FileFormat::Xlsx)?,
        Exporter::built_in("pdf", Kind::Pdf("export/pdf-layout.html.twig")),
        Exporter::built_in("print", Kind::Print),
    ]);
    exporters.extend(stored(database, true)?);
    // A document from the directory `templates/export/renderer`.
    exporters.push(Exporter {
        title: "timesheet".to_owned(),
        ..Exporter::built_in("timesheet.pdf.twig", Kind::Pdf(TIMESHEET_PDF))
    });
    Ok(exporters)
}

/// `getTimesheetExporterById($id)` and `getRendererById($id)`.
pub fn find(exporters: Vec<Exporter>, id: &str) -> Option<Exporter> {
    exporters.into_iter().find(|exporter| exporter.id == id)
}

/// The titles and the cells of a file.
#[derive(Debug, Clone)]
pub struct Table {
    pub columns: Vec<Column>,
    /// The translated titles.
    pub titles: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    /// Reads the cells of the records. `translate` gives the title for the
    /// name of a column.
    ///
    /// # Errors
    ///
    /// There is no column, or what the database reports.
    pub fn new(
        columns: Vec<Column>,
        records: &[Timesheet],
        translate: impl Fn(&str) -> Result<String, Thrown>,
    ) -> Result<Self, Thrown> {
        if columns.is_empty() {
            let message = "At least one column is required";
            return Err(Thrown::new("InvalidArgumentException", message, 0));
        }
        let titles = columns.iter().map(|column| translate(&column.title));
        let row = |record| {
            columns
                .iter()
                .map(|column| column.cell.read(record))
                .collect()
        };
        Ok(Self {
            titles: titles.collect::<Result<_, _>>()?,
            rows: records.iter().map(row).collect::<Result<_, _>>()?,
            columns,
        })
    }
}
