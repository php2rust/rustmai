//! `src/Export/Base/PdfTemplateRenderer.php`: what the template of a PDF file
//! with the columns of a stored template needs.

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value, php_array};
use serde_json::Value as Json;

use super::columns::Column;
use super::{Options, Template};
use crate::json;
use crate::pdf::{self, Margins};
use crate::timesheet::record::Timesheet;
use crate::twig::object::view_object;

/// `PdfFontType::AVAILABLE_FONTS`, with the names that a style sheet has for
/// them. The program takes the fonts that are installed.
const FONTS: [(&str, &str); 18] = [
    ("times", "Times New Roman, serif"),
    ("serif", "serif"),
    ("helvetica", "Helvetica, sans-serif"),
    ("sans", "sans-serif"),
    ("courier", "Courier New, monospace"),
    ("monospace", "monospace"),
    ("mono", "monospace"),
    ("sans-serif", "sans-serif"),
    ("dejavusanscondensed", "DejaVu Sans Condensed, sans-serif"),
    ("dejavusans", "DejaVu Sans, sans-serif"),
    ("dejavuserif", "DejaVu Serif, serif"),
    ("dejavuserifcondensed", "DejaVu Serif Condensed, serif"),
    ("dejavusansmono", "DejaVu Sans Mono, monospace"),
    ("freesans", "FreeSans, sans-serif"),
    ("freeserif", "FreeSerif, serif"),
    // The space is a mistake of Kimai that the stored templates have.
    (" freemono", "FreeMono, monospace"),
    ("sun-exta", "Sun-ExtA, serif"),
    ("unbatang", "UnBatang, serif"),
];

/// The font of a template that has none.
const DEFAULT_FONT: &str = "sans-serif";

/// The names of the paper that a template can have.
const FORMATS: [&str; 5] = ["A4", "A5", "A6", "Legal", "Letter"];

/// The space at the top and at the bottom, in millimetres.
const MARGIN: f32 = 22.0;

/// `App\Export\Package\Column` for the template.
#[derive(Debug)]
struct ColumnView(Column);

impl PhpObject for ColumnView {
    fn class(&self) -> &'static str {
        "App\\Export\\Package\\Column"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        ["getName", "getHeader", "extract"]
            .map(str::to_owned)
            .to_vec()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        match name {
            "getName" => Some(Ok(self.0.name().into())),
            "getHeader" => Some(Ok((&*self.0.title).into())),
            "extract" => {
                let record = arguments.first().and_then(Timesheet::of);
                Some(record.map_or(Ok(Value::Null), |record| self.0.extract(&record)))
            }
            _ => None,
        }
    }
}

/// The option with this name.
fn option<'a>(options: &'a Options, name: &str) -> &'a str {
    let value = options.get(name).and_then(Json::as_str);
    value.unwrap_or_default()
}

/// The names of the font in a style sheet.
fn font(options: &Options) -> &'static str {
    let name = option(options, "font");
    let font = FONTS.iter().find(|(known, _)| *known == name);
    font.map_or(DEFAULT_FONT, |(_, family)| *family)
}

/// `summary_columns`: the columns of the table with the sums, which is not
/// there if there are none.
pub fn summary_columns(options: &Options) -> Vec<&str> {
    let columns = option(options, "summary_columns").split(',');
    columns.filter(|column| !column.is_empty()).collect()
}

/// The paper and its margins.
pub fn paper(options: &Options) -> pdf::Options {
    let size = option(options, "pageSize");
    let size = FORMATS.iter().find(|known| **known == size);
    pdf::Options {
        format: size.copied().unwrap_or(FORMATS[0]).to_owned(),
        is_landscape: option(options, "orientation") == "landscape",
        margins: Margins {
            top: MARGIN,
            bottom: MARGIN,
            ..Margins::default()
        },
        ..pdf::Options::default()
    }
}

/// The variables of `export/renderer.pdf.twig` that come from the stored
/// template.
pub fn parameters(
    title: &str,
    template: &Template,
    options: &Options,
    columns: Vec<Column>,
) -> PhpArray {
    let columns = columns.into_iter();
    let columns = columns.map(|column| (column.id.clone(), Value::new_object(ColumnView(column))));
    let summary = summary_columns(options).into_iter().map(Value::from);
    php_array![
        "template" => view_object(
            "App\\Export\\Template",
            [("getTitle", title.into()), ("getOptions", json::php_array(options).into())],
        ),
        "locale" => template.locale.as_deref().map_or(Value::Null, Value::from),
        "font" => font(options),
        "columns" => columns.collect::<PhpArray>(),
        "summary" => PhpArray::list(summary),
    ]
}
