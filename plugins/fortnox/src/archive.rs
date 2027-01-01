//! `Service/PdfGenerator.php` and `Service/MonthlyExportService.php`: the
//! reports as files.

use std::collections::BTreeSet;
use std::io::{Cursor, Write as _};

use kimai_rs::controller::render_view;
use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::export::filename::ascii;
use kimai_rs::pdf::{self, Margins};
use kimai_rs::plugin::plugins;
use kimai_rs::repository::find_by_ids;
use kimai_rs::repository::query::Viewer;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::report::{Choice, DAY, Days, find, summary};

/// `iconv()` of PHP knows an ASCII letter only for the Latin letters. Those of
/// other scripts are missing in the name.
fn is_other_script(letter: char) -> bool {
    letter.is_alphabetic() && !matches!(letter, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

/// `slug($value)`: words of ASCII letters and digits.
fn slug(name: &str) -> Result<String, Thrown> {
    let name = ascii(&name.replace(is_other_script, "_"))?;
    let words = name.split(|letter: char| !letter.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    Ok(words.join("_"))
}

/// `filename($filter)` without the end `.pdf`.
pub(crate) fn name(customer: &Object, project: &Object, days: &Days) -> Result<String, Thrown> {
    let [customer, project] = [customer, project].map(|entity| slug(&read_text(entity, "name")?));
    let [begin, end] = days.texts(DAY);
    Ok(format!("{}_{}_{begin}_{end}", customer?, project?))
}

/// `summary($filter)`: the lines that other plugins add above the records.
fn lines(services: &Services, project: &Object, days: &Days) -> Result<Vec<Value>, Thrown> {
    let mut lines = Vec::new();
    for plugin in plugins() {
        let period = (&days.begin, &days.end);
        let more = plugin.time_report_lines(&services.database, project, period)?;
        lines.extend(more.into_iter().map(Value::from));
    }
    Ok(lines)
}

/// `generate($filter, $entries)`: the PDF of a project.
pub(crate) fn generate(
    services: &Services,
    request: &RequestHandle,
    (project, days): (&Object, &Days),
    entries: &[Object],
) -> Result<Vec<u8>, Throwable> {
    let lines = lines(services, project, days).map_err(throwable)?;
    let entries = entries.iter().cloned().map(Value::Object);
    let parameters = php_array![
        "entries" => PhpArray::list(entries),
        "summary" => PhpArray::list(lines),
    ];
    let page = render_view(
        services,
        request,
        "@Fortnox/fortnox/pdf.html.twig",
        parameters,
    )?;
    let options = pdf::Options {
        format: "A4".to_owned(),
        margins: Margins {
            top: 14.0,
            bottom: 14.0,
            side: 12.0,
            ..Margins::default()
        },
        ..pdf::Options::default()
    };
    pdf::convert(&String::from_utf8_lossy(&page), &options).map_err(throwable)
}

/// `createArchive(…)`: a ZIP file with the reports of all projects, and its
/// name. There is none if the viewer can see no records.
pub(crate) fn archive(
    services: &Services,
    request: &RequestHandle,
    viewer: &Viewer,
    days: &Days,
    choice: Choice,
) -> Result<Option<(Vec<u8>, String)>, Throwable> {
    let customers = summary(&services.database, days, choice).map_err(throwable)?;
    let projects = customers.iter().flat_map(|customer| {
        let projects = customer.get(&Key::from("projects"));
        let projects = projects.and_then(Value::as_array);
        projects.into_iter().flat_map(PhpArray::values)
    });
    let ids: Vec<_> = projects
        .filter_map(Value::as_array)
        .filter_map(|project| project.get(&Key::from("id")))
        .map(to_int)
        .collect();
    let manager = services.database.manager().map_err(throwable)?;
    let mut names = BTreeSet::new();
    let mut file = ZipWriter::new(Cursor::new(Vec::new()));
    for project in ids {
        let entities = find_by_ids(manager, PROJECT, &[project], &[]).map_err(throwable)?;
        let Some(entity) = entities.first() else {
            continue;
        };
        let Some(customer) = related(entity, "customer").map_err(throwable)? else {
            continue;
        };
        // The summary has the records of all users, and a report only those
        // that the viewer can see.
        let load = || {
            let parts = [id(&customer)?, project];
            let entries = find(&services.database, viewer.clone(), parts, days, choice)?;
            Ok::<_, Thrown>((entries, name(&customer, entity, days)?))
        };
        let (entries, mut name) = load().map_err(throwable)?;
        if entries.is_empty() {
            continue;
        }
        if !names.insert(name.clone()) {
            name = format!("{name}_{project}");
            names.insert(name.clone());
        }
        let content = generate(services, request, (entity, days), &entries)?;
        let options = SimpleFileOptions::default();
        let written = file
            .start_file(format!("{name}.pdf"), options)
            .and_then(|()| Ok(file.write_all(&content)?));
        written.map_err(|error| failure(&error))?;
    }
    if names.is_empty() {
        return Ok(None);
    }
    let file = file.finish().map_err(|error| failure(&error))?;
    let [begin, end] = days.texts(DAY);
    let name = if days.is_month().map_err(throwable)? {
        format!("fortnox_{}.zip", days.begin.format("Y-m"))
    } else {
        format!("fortnox_{begin}_{end}.zip")
    };
    Ok(Some((file.into_inner(), name)))
}

fn failure(error: &zip::result::ZipError) -> Throwable {
    throwable(Thrown::new("RuntimeException", error.to_string(), 0))
}
