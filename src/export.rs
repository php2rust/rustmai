//! `src/Export/ServiceExport.php`: the formats in which a user can get a
//! list. The files themselves are not ported.

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use serde_json::Value as Json;

use crate::doctrine::RequestDatabase;
use crate::json;

/// The formats that are always there. The name is also the message with the
/// title.
const FORMATS: [&str; 4] = ["pdf", "xlsx", "csv", "print"];

/// A format in which a user can get a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exporter {
    pub id: String,
    pub title: String,
}

/// `getTimesheetExporter()`: the formats for a list of time records. An
/// administrator can add templates that all users can use.
///
/// # Errors
///
/// What the database reports.
pub fn timesheet_exporters(database: &RequestDatabase) -> Result<Vec<Exporter>, Thrown> {
    let mut exporters: Vec<Exporter> = FORMATS
        .iter()
        .map(|format| Exporter {
            id: (*format).to_owned(),
            title: (*format).to_owned(),
        })
        .collect();
    let sql = "SELECT id, title, options FROM kimai2_export_templates \
               WHERE renderer IN ('csv', 'xlsx', 'pdf')";
    for row in database.rows(sql, &PhpArray::new())? {
        let text = |name: &str| {
            let text = row.get(&Key::from(name)).and_then(Value::to_php_string);
            text.map_or_default(|text| text.to_string_lossy().into_owned())
        };
        let options = json::object(&text("options")).unwrap_or_default();
        if options.get("user_access").and_then(Json::as_bool) == Some(true) {
            exporters.push(Exporter {
                id: text("id"),
                title: text("title"),
            });
        }
    }
    Ok(exporters)
}
