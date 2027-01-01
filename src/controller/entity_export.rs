//! `exportAction()` of the controllers for customers and projects: a workbook
//! with all entities that a search finds.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use super::locale;
use super::timesheet_export::attachment;
use crate::constants::SOFTWARE;
use crate::error::throwable;
use crate::export::FileFormat;
use crate::export::entity::{self, Column, Extra, Table};
use crate::services::Services;
use crate::twig::translator::RequestTranslator;

/// The file with these entities. `name` is a part of its name.
///
/// # Errors
///
/// What a voter or the workbook reports.
pub fn entity_file(
    services: &Services,
    request: &RequestHandle,
    columns: &[Column],
    extra: Extra,
    entities: &[Object],
    name: &str,
) -> Result<Response, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let table = Table::new(
        columns,
        extra,
        entities,
        |label| {
            let title = translator.trans(Some(label.as_bytes()), &PhpArray::new(), None, None);
            Ok(title.map_err(throwable)?.to_string_lossy().into_owned())
        },
        |permission, entity| services.is_granted_on(permission, &Value::Object(entity.clone())),
    )?;
    let content = entity::file(&table).map_err(throwable)?;
    // Kimai also writes the month after the minutes.
    let time = DateTimeImmutable::now().format("YmdHim");
    let name = format!("{}-{name}_{time}.xlsx", SOFTWARE.to_lowercase());
    attachment(content, &name, FileFormat::Xlsx.content_type())
}
