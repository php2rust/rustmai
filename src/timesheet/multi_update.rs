//! `src/Form/MultiUpdate/TimesheetMultiUpdateDTO.php`, and the part of
//! `multiUpdate()` of `src/Controller/TimesheetAbstractController.php` that
//! changes the records.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};

use super::record::{Timesheet, elements, optional_float};
use crate::doctrine::entity::text;

/// What happens to the description of the records.
#[derive(Debug, Clone, PartialEq)]
enum Description {
    Keep,
    Append(String),
    Replace(Option<String>),
}

/// What happens to the rates of the records.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rates {
    Keep,
    Recalculate,
    Fixed(f64),
    Hourly(f64),
}

/// The changes for all selected records.
#[derive(Debug)]
pub struct MultiUpdate {
    description: Description,
    replaces_tags: bool,
    tags: Vec<Object>,
    activity: Option<Object>,
    project: Option<Object>,
    user: Option<Object>,
    is_exported: Option<bool>,
    is_billable: Option<bool>,
    pause: Option<i64>,
    rates: Rates,
}

impl MultiUpdate {
    /// The changes that the data of the form has.
    ///
    /// # Errors
    ///
    /// The tags are no list.
    pub fn of(data: &PhpArray) -> Result<Self, Thrown> {
        let value = |name| data.get(&Key::from(name)).cloned().unwrap_or_default();
        let entity = |name| match value(name) {
            Value::Object(entity) => Some(entity),
            _ => None,
        };
        let filled = |name| Some(value(name)).filter(|value| !value.is_null());
        let is_on = |name| value(name).is_truthy();
        let rate = |name| optional_float(&value(name));
        let rates = if is_on("recalculateRates") {
            Rates::Recalculate
        } else if let Some(rate) = rate("fixedRate") {
            Rates::Fixed(rate)
        } else {
            rate("hourlyRate").map_or(Rates::Keep, Rates::Hourly)
        };
        let description = match text(&value("description")) {
            description if is_on("replaceDescription") => Description::Replace(description),
            Some(added) if !added.is_empty() => Description::Append(added),
            _ => Description::Keep,
        };
        Ok(Self {
            description,
            replaces_tags: is_on("replaceTags"),
            tags: elements(&value("tags"))?,
            activity: entity("activity"),
            project: entity("project"),
            user: entity("user"),
            is_exported: filled("exported").map(|value| value.is_truthy()),
            is_billable: filled("billable").map(|value| value.is_truthy()),
            pause: filled("break").map(|value| to_int(&value)),
            rates,
        })
    }

    /// If the user did not change a field.
    pub fn is_empty(&self) -> bool {
        self.description == Description::Keep
            && !self.replaces_tags
            && self.tags.is_empty()
            && self.activity.is_none()
            && self.project.is_none()
            && self.user.is_none()
            && self.is_exported.is_none()
            && self.is_billable.is_none()
            && self.pause.is_none()
            && self.rates == Rates::Keep
    }

    /// Changes one record.
    ///
    /// # Errors
    ///
    /// What the entity reports.
    pub fn apply(&self, record: &Timesheet) -> Result<(), Thrown> {
        match &self.description {
            Description::Keep => {}
            Description::Append(added) => {
                let old = record.description()?;
                record.set_description(Some(&format!("{old}\n{added}")))?;
            }
            Description::Replace(description) => {
                record.set_description(description.as_deref())?;
            }
        }
        if self.replaces_tags {
            for tag in record.tags()? {
                record.remove_tag(&tag)?;
            }
        }
        for tag in &self.tags {
            record.add_tag(tag)?;
        }
        if let Some(activity) = &self.activity {
            record.set_activity(activity)?;
        }
        if let Some(project) = &self.project {
            record.set_project(project)?;
        }
        if let Some(user) = &self.user {
            record.set_user(user)?;
        }
        if let Some(is_exported) = self.is_exported {
            record.set_exported(is_exported)?;
        }
        if let Some(is_billable) = self.is_billable {
            record.set_billable(is_billable)?;
        }
        if let Some(pause) = self.pause {
            record.set_pause(pause)?;
        }
        self.apply_rates(record)
    }

    fn apply_rates(&self, record: &Timesheet) -> Result<(), Thrown> {
        let (fixed, hourly) = match self.rates {
            Rates::Keep => return Ok(()),
            Rates::Recalculate => return record.reset_rates(),
            Rates::Fixed(rate) => (Some(rate), None),
            Rates::Hourly(rate) => (None, Some(rate)),
        };
        record.set_fixed_rate(fixed)?;
        record.set_hourly_rate(hourly)?;
        record.set_internal_rate(None)
    }
}
