//! `Import/Target.php`: where a person, a placeholder or a project of Forecast
//! goes.

use kimai_rs::doctrine::entity::{id_of, read, read_text, related, text, write};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use planner::entity::trim;

use crate::entity::{is_on, now};
use crate::reservation::Reservations;

/// The kind of a target, which the database has as the action of a decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    User,
    /// A customer, and perhaps one of its projects.
    Work,
    TimeOff,
    Reservation,
    Skip,
}

impl Kind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Work => "work",
            Self::TimeOff => "time_off",
            Self::Reservation => "reservation",
            Self::Skip => "skip",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        [
            Self::User,
            Self::Work,
            Self::TimeOff,
            Self::Reservation,
            Self::Skip,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
    }
}

#[derive(Clone)]
pub(crate) struct Target {
    pub(crate) kind: Kind,
    pub(crate) user: Option<Object>,
    pub(crate) customer: Option<Object>,
    pub(crate) project: Option<Object>,
    /// The id of a reservation of the planner.
    pub(crate) reservation: Option<i64>,
    /// Nobody made this decision: it comes from a mail address or a name.
    pub(crate) is_automatic: bool,
    pub(crate) comment: Option<String>,
}

impl Target {
    pub(crate) const fn new(kind: Kind) -> Self {
        Self {
            kind,
            user: None,
            customer: None,
            project: None,
            reservation: None,
            is_automatic: false,
            comment: None,
        }
    }

    pub(crate) fn user(user: Object) -> Self {
        Self {
            user: Some(user),
            ..Self::new(Kind::User)
        }
    }

    pub(crate) fn work(customer: Object, project: Option<Object>) -> Self {
        Self {
            customer: Some(customer),
            project,
            ..Self::new(Kind::Work)
        }
    }

    pub(crate) fn reservation(id: i64) -> Self {
        Self {
            reservation: Some(id),
            ..Self::new(Kind::Reservation)
        }
    }

    pub(crate) fn automatic(self) -> Self {
        Self {
            is_automatic: true,
            ..self
        }
    }

    /// `withComment($comment)`: there is no plan for a comment of a person or
    /// of a project that is not imported.
    #[must_use]
    pub(crate) fn with_comment(self, comment: Option<&str>) -> Self {
        let comment = comment.map(trim).filter(|comment| !comment.is_empty());
        let comment = comment.filter(|_| !matches!(self.kind, Kind::User | Kind::Skip));
        Self {
            comment: comment.map(str::to_owned),
            ..self
        }
    }

    pub(crate) fn is_skip(&self) -> bool {
        self.kind == Kind::Skip
    }

    /// What the pages show.
    pub(crate) fn value(&self, reservations: &Reservations) -> Result<Value, Thrown> {
        let object = |object: &Option<Object>| object.clone().map_or(Value::Null, Value::Object);
        let name = self.reservation.map(|id| reservations.name(id));
        let name = name.transpose()?;
        Ok(php_array![
            "kind" => self.kind.name(),
            "user" => object(&self.user),
            "customer" => object(&self.customer),
            "project" => object(&self.project),
            "reservationName" => name.map_or(Value::Null, Value::from),
            "automatic" => self.is_automatic,
            "comment" => self.comment.as_deref().map_or(Value::Null, Value::from),
        ]
        .into())
    }
}

/// `Mapping::toTarget()`: nothing if the target does not exist any more.
pub(crate) fn of_mapping(mapping: &Object) -> Result<Option<Target>, Thrown> {
    let Some(kind) = Kind::named(&read_text(mapping, "action")?) else {
        return Ok(None);
    };
    let target = match kind {
        Kind::User => related(mapping, "user")?.map(Target::user),
        Kind::Work => work_of(mapping)?,
        Kind::Reservation => {
            let id = read(mapping, "reservation")?;
            (!id.is_null()).then(|| Target::reservation(to_int(&id)))
        }
        kind => Some(Target::new(kind)),
    };
    let comment = text(&read(mapping, "comment")?);
    Ok(target.map(|target| target.with_comment(comment.as_deref())))
}

/// `workTarget()`. A decision for a project is not one for its customer, if
/// the project does not exist any more or has another customer.
fn work_of(mapping: &Object) -> Result<Option<Target>, Thrown> {
    let Some(customer) = related(mapping, "customer")? else {
        return Ok(None);
    };
    let project = related(mapping, "project")?;
    if is_on(mapping, "hadProject")? {
        let owner = project.as_ref().map(|one| related(one, "customer"));
        let owner = owner.transpose()?.flatten();
        let owner = owner.as_ref().map(id_of).transpose()?.flatten();
        if owner.is_none() || owner != id_of(&customer)? {
            return Ok(None);
        }
    }
    Ok(Some(Target::work(customer, project)))
}

/// `Mapping::apply($target)`.
pub(crate) fn apply(mapping: &Object, target: &Target) -> Result<(), Thrown> {
    let object = |object: &Option<Object>| object.clone().map_or(Value::Null, Value::Object);
    write(mapping, "action", target.kind.name().into())?;
    write(mapping, "user", object(&target.user))?;
    write(mapping, "customer", object(&target.customer))?;
    write(mapping, "project", object(&target.project))?;
    let reservation = target.reservation.map_or(Value::Null, Value::Int);
    write(mapping, "reservation", reservation)?;
    let comment = target.comment.as_deref().map_or(Value::Null, Value::from);
    write(mapping, "comment", comment)?;
    write(mapping, "hadProject", target.project.is_some().into())?;
    write(mapping, "updatedAt", now())
}
