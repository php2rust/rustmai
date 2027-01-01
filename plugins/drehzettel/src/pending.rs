//! `Service/PendingFilmDays.php` and `TimesheetSaveSubscriber`: what the form
//! of a record and the save of the record tell each other.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use php2rs_compatibility_tools::value::{Object, PhpObject};

use crate::domain::patch::Patch;
use crate::model::Engagement;

/// What waits until the record is saved.
#[derive(Default)]
pub(crate) struct Waiting {
    /// The values that the user gave in the form.
    pub(crate) patch: Option<Patch>,
    /// The engagement and the day before the change.
    pub(crate) before: Option<(Engagement, String)>,
}

thread_local! {
    /// The records of this request.
    static WAITING: RefCell<Vec<(Weak<dyn PhpObject>, Waiting)>> = const { RefCell::new(Vec::new()) };
}

/// Changes what waits for a record.
pub(crate) fn keep(record: &Object, change: impl FnOnce(&mut Waiting)) {
    WAITING.with_borrow_mut(|all| {
        all.retain(|(known, _)| known.strong_count() > 0);
        let record = Arc::downgrade(record);
        let place = all.iter().position(|(known, _)| known.ptr_eq(&record));
        let place = place.unwrap_or_else(|| {
            all.push((record, Waiting::default()));
            all.len() - 1
        });
        if let Some((_, waiting)) = all.get_mut(place) {
            change(waiting);
        }
    });
}

/// Takes what waits for a record.
pub(crate) fn take(record: &Object) -> Waiting {
    WAITING.with_borrow_mut(|all| {
        let record = Arc::downgrade(record);
        let place = all.iter().position(|(known, _)| known.ptr_eq(&record));
        place.map_or_else(Waiting::default, |place| all.swap_remove(place).1)
    })
}
