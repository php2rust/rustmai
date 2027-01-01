//! `Report/SharedReportManager.php`: the rules for a new link.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{related, write};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};

use crate::entity::date;
use crate::repository;

/// Why a link is not valid.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    NoScope,
    NoDates,
    EndBeforeStart,
}

impl Problem {
    /// The name of its message.
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::NoScope => "error.no_scope",
            Self::NoDates => "error.no_dates",
            Self::EndBeforeStart => "error.end_before_start",
        }
    }
}

/// `validate($report)`.
pub(crate) fn validate(report: &Object) -> Result<Option<Problem>, Thrown> {
    if related(report, "project")?.is_none() && related(report, "customer")?.is_none() {
        return Ok(Some(Problem::NoScope));
    }
    let dates = (date(report, "dateStart")?, date(report, "dateEnd")?);
    let (Some(begin), Some(end)) = dates else {
        return Ok(Some(Problem::NoDates));
    };
    let is_wrong = end.get_timestamp() < begin.get_timestamp();
    Ok(is_wrong.then_some(Problem::EndBeforeStart))
}

/// `create($report, $creator)`. A report about a project has no customer,
/// which would be all projects of this customer.
pub(crate) fn create(
    database: &RequestDatabase,
    report: &Object,
    creator: Object,
) -> Result<(), Thrown> {
    if related(report, "project")?.is_some() {
        write(report, "customer", Value::Null)?;
    }
    write(report, "createdBy", Value::Object(creator))?;
    repository::save(database, report)
}
