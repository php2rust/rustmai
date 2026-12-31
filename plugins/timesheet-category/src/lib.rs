//! A port of [`TimesheetCategoryBundle`](https://github.com/backoffice-plus/kimai-timesheet-category-bundle).
//!
//! A client of the API can read the category of a record, and give it in the
//! header `FORM-CATEGORY` of a new record.

use kimai_rs::doctrine::entity::{read, write};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

/// The property, and its name in an answer.
const CATEGORY: &str = "category";
/// The header with the category of a new record.
const HEADER: &str = "form-category";

/// The plugin.
pub struct TimesheetCategory;

impl Plugin for TimesheetCategory {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "TimesheetCategoryBundle",
            name: "TimesheetCategoryBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    /// `onPreCreate($event)`.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        if (event.kind, event.moment) != (Kind::Timesheet, Moment::CreatePre) {
            return Ok(());
        }
        let request = event
            .services()
            .and_then(|services| services.request_stack.get_current_request());
        let Some(request) = request else {
            return Ok(());
        };
        let category = request.with(|request| request.headers().get(HEADER, None));
        let category = category.map_or(Value::Null, Value::String);
        if category.is_truthy() {
            for record in event.records {
                write(record, CATEGORY, category.clone())?;
            }
        }
        Ok(())
    }

    /// `TimesheetWithCategory`: a record in the API has its category.
    fn change_api_answer(&self, entity: &Object, values: &mut PhpArray) -> Result<(), Thrown> {
        if entity.instance_of(TIMESHEET) {
            values.insert(CATEGORY, read(entity, CATEGORY)?);
        }
        Ok(())
    }
}
