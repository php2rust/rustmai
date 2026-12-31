//! A port of [`CodalityBundle`](https://github.com/tinboyko/kimai-timesheet-renderer).
//!
//! A page with the time records of a search as one list. It adds the durations of
//! records that have the same description on the same day.
//!
//! The PHP plugin does not start with Kimai 2.78, because its methods
//! `setTemplate()` and `setId()` do not fit those of Kimai. It also adds a duration
//! to the wrong record, or stops, when an earlier record in the list was added to
//! another one. Here each duration goes to the record with the same description.

use kimai_rs::controller::render;
use kimai_rs::error::throwable;
use kimai_rs::export::{OwnExport, OwnExporter};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();

const TEMPLATE: &str = "@Codality/export.ggsa.twig";

/// One line of the list.
struct Line {
    description: String,
    /// The day of the begin.
    day: String,
    begin: Value,
    duration: i64,
}

/// The lines for the records. A record belongs to the first line with its
/// description, if that line is for the same day.
fn lines(records: &[Timesheet]) -> Result<Vec<Line>, Thrown> {
    let mut lines: Vec<Line> = Vec::new();
    for record in records {
        let begin = record.begin()?;
        let line = Line {
            description: record.description()?,
            day: begin
                .as_ref()
                .map_or_default(|begin| begin.format("Y-m-d")),
            begin: begin.map_or(Value::Null, DateTime::object),
            duration: record.duration()?.unwrap_or_default(),
        };
        let has_text = !line.description.is_empty();
        let known = lines
            .iter_mut()
            .find(|known| has_text && known.description == line.description)
            .filter(|known| known.day == line.day);
        match known {
            Some(known) => known.duration += line.duration,
            None => lines.push(line),
        }
    }
    Ok(lines)
}

/// `TimesheetIdRenderer`.
struct TimesheetIdRenderer;

impl OwnExporter for TimesheetIdRenderer {
    fn id(&self) -> &'static str {
        "ggsa"
    }

    fn title(&self) -> &'static str {
        "GGSA"
    }

    fn group(&self) -> &'static str {
        "html"
    }

    fn render(&self, export: &OwnExport<'_>) -> Result<Response, Throwable> {
        let lines = lines(export.records).map_err(throwable)?;
        let entries = lines.into_iter().map(|line| {
            let entry = php_array![
                "begin" => line.begin,
                "duration" => line.duration,
                "description" => line.description,
            ];
            Value::Array(entry)
        });
        let parameters = php_array![
            "entries" => PhpArray::list(entries),
            "query" => export.view.clone(),
        ];
        render(export.services, export.request, TEMPLATE, parameters)
    }
}

/// The plugin.
pub struct Codality;

impl Plugin for Codality {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CodalityBundle",
            name: "Codality Mods",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn timesheet_exporters(&self) -> &'static [&'static dyn OwnExporter] {
        &[&TimesheetIdRenderer]
    }
}
