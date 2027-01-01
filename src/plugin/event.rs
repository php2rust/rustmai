//! `src/Event/`: what happens to a record, for the plugins.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown};

use super::plugins;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::id_of;
use crate::services::Services;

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
    /// The program signs a new user in, after the user opened the link in the
    /// mail. This is not for the page with the form.
    InteractiveLogin,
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
    /// The state that an invoice had ([`Moment::StatusChanged`]).
    pub previous_status: Option<&'a str>,
    pub database: &'a RequestDatabase,
}

impl Event<'_> {
    /// The services of the request, such as the user who is signed in, the
    /// settings and the request itself. In a console command nobody is signed in.
    pub fn services(&self) -> Option<Arc<Services>> {
        self.database.services()
    }

    /// The name of the class in Kimai, without its namespace.
    pub fn name(&self) -> String {
        Self::class_name(self.kind, self.moment)
    }

    fn class_name(kind: Kind, moment: Moment) -> String {
        let moment = match (moment, kind) {
            (Moment::Delete, Kind::Timesheet | Kind::User) => "DeletePre".to_owned(),
            (Moment::DeleteMultiple, _) => "DeleteMultiplePre".to_owned(),
            (Moment::Create, Kind::Invoice) => "Created".to_owned(),
            (moment, _) => format!("{moment:?}"),
        };
        format!("{kind:?}{moment}Event")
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

/// The records of an event.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub database: &'a RequestDatabase,
    pub kind: Kind,
    pub records: &'a [Object],
    /// See [`Event::other`].
    pub other: Option<&'a Object>,
}

impl<'a> Subject<'a> {
    /// One record.
    pub const fn new(database: &'a RequestDatabase, kind: Kind, record: &'a Object) -> Self {
        Self {
            database,
            kind,
            records: std::slice::from_ref(record),
            other: None,
        }
    }

    /// The same with the other record.
    #[must_use]
    pub const fn with_other(self, other: Option<&'a Object>) -> Self {
        Self { other, ..self }
    }

    const fn event(self, moment: Moment) -> Event<'a> {
        Event {
            kind: self.kind,
            moment,
            records: self.records,
            other: self.other,
            previous_status: None,
            database: self.database,
        }
    }

    /// Tells all plugins what happens.
    ///
    /// # Errors
    ///
    /// See [`dispatch`].
    pub fn notify(self, moment: Moment) -> Result<(), Thrown> {
        dispatch(&self.event(moment))
    }

    /// Tells the plugins that an invoice has another state now.
    ///
    /// # Errors
    ///
    /// See [`dispatch`].
    pub fn notify_status(self, previous: &str) -> Result<(), Thrown> {
        dispatch(&Event {
            previous_status: Some(previous),
            ..self.event(Moment::StatusChanged)
        })
    }

    /// Changes the database between two events.
    ///
    /// # Errors
    ///
    /// What a plugin or `change` reports.
    pub fn around<E: From<Thrown>>(
        self,
        [before, after]: [Moment; 2],
        change: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), E> {
        self.notify(before)?;
        change()?;
        Ok(self.notify(after)?)
    }

    /// Stores a new or a changed record between the two events for it.
    ///
    /// # Errors
    ///
    /// What a plugin or the database reports.
    pub fn store(self) -> Result<(), Thrown> {
        let mut moments = [Moment::UpdatePre, Moment::UpdatePost];
        for record in self.records {
            if id_of(record)?.is_none() {
                moments = [Moment::CreatePre, Moment::CreatePost];
            }
        }
        self.around(moments, || {
            let mut records = self.records.iter();
            records.try_for_each(|record| self.database.store(record))
        })
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{Event, Kind, Moment};

    /// The names of the classes in `src/Event/` of Kimai.
    #[rstest]
    #[case::new_record(Kind::Project, Moment::Create, "ProjectCreateEvent")]
    #[case::stored(Kind::Team, Moment::CreatePost, "TeamCreatePostEvent")]
    #[case::deletion(Kind::Customer, Moment::Delete, "CustomerDeleteEvent")]
    #[case::deletion_of_a_timesheet(Kind::Timesheet, Moment::Delete, "TimesheetDeletePreEvent")]
    #[case::deletion_of_a_user(Kind::User, Moment::Delete, "UserDeletePreEvent")]
    #[case::many(
        Kind::Timesheet,
        Moment::DeleteMultiple,
        "TimesheetDeleteMultiplePreEvent"
    )]
    #[case::invoice(Kind::Invoice, Moment::Create, "InvoiceCreatedEvent")]
    #[case::status(Kind::Invoice, Moment::StatusChanged, "InvoiceStatusChangedEvent")]
    #[case::login(Kind::User, Moment::InteractiveLogin, "UserInteractiveLoginEvent")]
    #[case::password(Kind::User, Moment::PasswordChanged, "UserPasswordChangedEvent")]
    fn names(#[case] kind: Kind, #[case] moment: Moment, #[case] expected: &str) {
        assert_eq!(Event::class_name(kind, moment), expected);
    }
}
