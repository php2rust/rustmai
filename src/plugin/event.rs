//! `src/Event/`: what happens to a record, for the plugins.

use php2rs_compatibility_tools::value::{Object, Thrown};

use super::plugins;
use crate::doctrine::RequestDatabase;

/// What a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Activity,
    Customer,
    Invoice,
    Project,
    Team,
    Timesheet,
    User,
}

/// What happens to a record. `Pre` is before the database changes, and a
/// plugin can still change the record. Kimai has only some of the pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// A new record has its first values. Nothing is stored yet.
    Create,
    CreatePre,
    CreatePost,
    UpdatePre,
    UpdatePost,
    /// Before the deletion.
    Delete,
    DeletePost,
    /// Before the deletion of many records.
    DeleteMultiple,
    UpdateMultiplePre,
    UpdateMultiplePost,
    StopPre,
    StopPost,
    /// A record starts again. [`Event::other`] is the old one.
    RestartPre,
    RestartPost,
    /// [`Event::other`] is the original.
    DuplicatePre,
    DuplicatePost,
    /// A user has a new password.
    PasswordChanged,
    /// An invoice has another state.
    StatusChanged,
}

/// One event.
pub struct Event<'a> {
    pub kind: Kind,
    pub moment: Moment,
    /// The records, of which there is only one except for the moments with
    /// `Multiple`.
    pub records: &'a [Object],
    /// The original of a copy, or the record that replaces a deleted one.
    pub other: Option<&'a Object>,
    pub database: &'a RequestDatabase,
}

impl Event<'_> {
    /// The name of the class in Kimai, without its namespace.
    pub fn name(&self) -> String {
        let moment = match (self.moment, self.kind) {
            (Moment::Delete, Kind::Timesheet | Kind::User) => "DeletePre".to_owned(),
            (Moment::DeleteMultiple, _) => "DeleteMultiplePre".to_owned(),
            (Moment::Create, Kind::Invoice) => "Created".to_owned(),
            (moment, _) => format!("{moment:?}"),
        };
        format!("{:?}{moment}Event", self.kind)
    }
}

/// Tells all plugins about an event.
///
/// # Errors
///
/// What a plugin reports. It stops the change.
pub fn dispatch(event: &Event<'_>) -> Result<(), Thrown> {
    plugins()
        .iter()
        .try_for_each(|plugin| plugin.on_event(event))
}

/// Tells all plugins what happens to one record.
///
/// # Errors
///
/// See [`dispatch`].
pub fn notify(
    database: &RequestDatabase,
    kind: Kind,
    moment: Moment,
    record: &Object,
) -> Result<(), Thrown> {
    dispatch(&Event {
        kind,
        moment,
        records: std::slice::from_ref(record),
        other: None,
        database,
    })
}

/// Stores a record between the two events for a new or a changed one.
///
/// # Errors
///
/// What a plugin or `store` reports.
pub fn around_save(
    database: &RequestDatabase,
    kind: Kind,
    is_new: bool,
    record: &Object,
    store: impl FnOnce() -> Result<(), Thrown>,
) -> Result<(), Thrown> {
    let (before, after) = if is_new {
        (Moment::CreatePre, Moment::CreatePost)
    } else {
        (Moment::UpdatePre, Moment::UpdatePost)
    };
    notify(database, kind, before, record)?;
    store()?;
    notify(database, kind, after, record)
}
