//! `Calendar/` and `EventSubscriber/CalendarSubscriber.php`: calendars and a
//! box with entries for the page of the calendar.

use kimai_rs::calendar::{CalendarSource, DragEntry, DragSource, SourceType};
use kimai_rs::doctrine::entity::read;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, php_array};

/// The minutes of the breaks.
const BREAKS: [i64; 3] = [15, 30, 60];

pub(crate) fn google(user: &User) -> CalendarSource {
    let name = user.username();
    CalendarSource::google(
        format!("example of {name}"),
        format!("{name}@group.calendar.example.test"),
        "#ff0000",
    )
}

pub(crate) fn sources(user: &User) -> Vec<CalendarSource> {
    let holidays = CalendarSource {
        kind: SourceType::Ical,
        id: "holidays".to_owned(),
        uri: "/holidays.ics?a=1&b=2".to_owned(),
        color: "#ffffff".to_owned(),
        options: PhpArray::new(),
    };
    let shifts = CalendarSource {
        kind: SourceType::Json,
        id: "shifts".to_owned(),
        uri: format!("/shifts/{}", user.id()),
        color: "#00ff00".to_owned(),
        options: php_array!["editable" => false, "name" => "Shifts <1/2>"],
    };
    vec![holidays, shifts]
}

/// Breaks that the user can drag into the calendar.
pub(crate) fn breaks(maximum: i64) -> DragSource {
    let count = usize::try_from(maximum).unwrap_or_default();
    let entries = BREAKS.iter().take(count).map(|minutes| DragEntry {
        data: php_array!["minutes" => *minutes, "description" => "Break & \"rest\""],
        title: format!("{minutes} min."),
        color: "#cccccc".to_owned(),
        block: None,
        activity: None,
        project: None,
    });
    DragSource {
        title: "example.title",
        domain: "messages",
        route: "patch_timesheet",
        parameters: php_array!["id" => "1"],
        replacer: php_array!["1" => "minutes"],
        method: "PATCH",
        entries: entries.collect(),
        template: None,
    }
}

/// Records that nobody pays are not a good pattern for new ones.
pub(crate) fn keep_billable(records: &mut Vec<Object>) -> Result<(), Thrown> {
    let billable = records
        .iter()
        .map(|record| Ok(read(record, "billable")?.is_truthy()));
    let billable = billable.collect::<Result<Vec<_>, Thrown>>()?;
    let mut billable = billable.into_iter();
    records.retain(|_| billable.next().unwrap_or(true));
    Ok(())
}
