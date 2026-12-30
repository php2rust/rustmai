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
pub mod xlsx;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use serde_json::{Map, Value as Json};

pub use self::cell::Cell;
use self::columns::Column;
use crate::doctrine::RequestDatabase;
use crate::timesheet::record::Timesheet;
use crate::{json, locales};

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
}

/// A format in which a user can get a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exporter {
    pub id: String,
    /// The title, or the message with the title.
    pub title: String,
    pub kind: Kind,
}

impl Exporter {
    /// An exporter that is always there. Its id is also its title.
    fn built_in(id: &str, kind: Kind) -> Self {
        Self {
            id: id.to_owned(),
            title: id.to_owned(),
            kind,
        }
    }

    /// `createTemplateFromExportTemplate($template)` for a template that all
    /// users can use, or `None`.
    fn stored(row: &PhpArray) -> Option<Self> {
        let optional = |name: &str| {
            let value = row.get(&Key::from(name)).filter(|value| !value.is_null());
            let text = value.and_then(Value::to_php_string);
            text.map(|text| text.to_string_lossy().into_owned())
        };
        let text = |name: &str| optional(name).unwrap_or_default();
        let options = json::object(&text("options")).unwrap_or_default();
        if options.get("user_access").and_then(Json::as_bool) != Some(true) {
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
            kind,
        })
    }
}

/// `getTimesheetExporter()`: the formats for a list of time records.
///
/// # Errors
///
/// What the database reports.
pub fn timesheet_exporters(database: &RequestDatabase) -> Result<Vec<Exporter>, Thrown> {
    let spreadsheet = |format| Kind::Spreadsheet(format, Template::default());
    let mut exporters = vec![
        Exporter::built_in("pdf", Kind::Pdf("export/renderer/timesheet.pdf.twig")),
        Exporter::built_in("xlsx", spreadsheet(FileFormat::Xlsx)),
        Exporter::built_in("csv", spreadsheet(FileFormat::Csv)),
        Exporter::built_in("print", Kind::Print),
    ];
    let sql = "SELECT id, title, renderer, language, columns, options FROM kimai2_export_templates";
    let rows = database.rows(sql, &PhpArray::new())?;
    exporters.extend(rows.iter().filter_map(Exporter::stored));
    Ok(exporters)
}

/// `getTimesheetExporterById($id)`.
///
/// # Errors
///
/// What the database reports.
pub fn timesheet_exporter(
    database: &RequestDatabase,
    id: &str,
) -> Result<Option<Exporter>, Thrown> {
    let exporters = timesheet_exporters(database)?;
    Ok(exporters.into_iter().find(|exporter| exporter.id == id))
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
        let titles = columns.iter().map(|column| translate(column.title));
        let row = |record| columns.iter().map(|column| (column.cell)(record)).collect();
        Ok(Self {
            titles: titles.collect::<Result<_, _>>()?,
            rows: records.iter().map(row).collect::<Result<_, _>>()?,
            columns,
        })
    }
}
