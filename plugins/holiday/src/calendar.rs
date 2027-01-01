//! `EventSubscriber/CalendarSourceSubscriber.php`: the calendars for the
//! calendar page of Kimai.

use kimai_rs::calendar::{CalendarSource, SourceType};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::PhpArray;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;

/// `onCalendarSource($event)`.
pub(crate) fn sources(services: &Services) -> Result<Vec<CalendarSource>, Throwable> {
    let source = |id: &str, route: &str, color: &str| -> Result<_, Throwable> {
        let kind = ReferenceType::AbsoluteUrl;
        let uri = services
            .router
            .generate(route.as_bytes(), PhpArray::new(), kind)
            .map_err(throwable)?;
        Ok(CalendarSource {
            kind: SourceType::Json,
            id: id.to_owned(),
            uri: uri.to_string_lossy().into_owned(),
            color: color.to_owned(),
            options: PhpArray::new(),
        })
    };
    let mut sources = Vec::new();
    let sees_absences = services.is_granted("absence")?;
    if sees_absences {
        sources.push(source(
            "holiday_absences",
            "holiday_calendar_absences",
            "var(--kimai-holiday)",
        )?);
    }
    if sees_absences || services.is_granted("hours_own_profile")? || services.is_granted("hours")? {
        sources.push(source(
            "holiday_public_holidays",
            "holiday_calendar_public_holidays",
            "var(--kimai-public-holiday)",
        )?);
    }
    Ok(sources)
}
