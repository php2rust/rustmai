//! `src/Project/ProjectDuplicationService.php`: copies a project with its
//! teams, rates, own fields and activities.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::construct;

use super::service::ProjectService;
use super::{link, set_date};
use crate::activity::service::ActivityService;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{change, items, read, write};
use crate::doctrine::getters::project_date;
use crate::doctrine::mapping::{
    ACTIVITY, ACTIVITY_META, ACTIVITY_RATE, PROJECT, PROJECT_META, PROJECT_RATE,
};
use crate::validator::SaveError;
use crate::{activity, repository};

/// What a copy of a project keeps. It gets another number.
const PROJECT_PROPERTIES: [&str; 17] = [
    "customer",
    "orderNumber",
    "orderDate",
    "start",
    "end",
    "lockedUntil",
    "timezone",
    "comment",
    "visible",
    "billable",
    "invoiceText",
    "globalActivities",
    "color",
    "budget",
    "timeBudget",
    "budgetType",
    "name",
];
/// What a copy of an activity keeps. It has no number.
const ACTIVITY_PROPERTIES: [&str; 9] = [
    "name",
    "comment",
    "visible",
    "billable",
    "invoiceText",
    "color",
    "budget",
    "timeBudget",
    "budgetType",
];
const META_PROPERTIES: [&str; 3] = ["name", "value", "visible"];
const RATE_PROPERTIES: [&str; 4] = ["user", "rate", "internalRate", "isFixed"];

/// A new object with the values of some properties of another one.
fn copy(class: &str, original: &Object, properties: &[&str]) -> Result<Object, Thrown> {
    let copy = construct(class, &[])?;
    for property in properties {
        write(&copy, property, read(original, property)?)?;
    }
    Ok(copy)
}

/// Copies the own fields of an entity. `owner` is the property of a field with
/// the entity.
fn copy_meta(class: &str, owner: &str, original: &Object, new: &Object) -> Result<(), Thrown> {
    for field in items(original, "meta")? {
        let field = copy(class, &field, &META_PROPERTIES)?;
        write(&field, owner, Value::Object(new.clone()))?;
        change(new, "meta", &field, true)?;
    }
    Ok(())
}

/// `ProjectDuplicationService`.
pub struct ProjectDuplicationService {
    pub database: Arc<RequestDatabase>,
    pub projects: ProjectService,
    pub activities: ActivityService,
}

impl ProjectDuplicationService {
    /// Copies the rates of an entity to a new one.
    fn copy_rates(
        &self,
        class: &str,
        owner: &str,
        rates: &[Object],
        new: &Object,
    ) -> Result<(), Thrown> {
        for rate in rates {
            let rate = copy(class, rate, &RATE_PROPERTIES)?;
            write(&rate, owner, Value::Object(new.clone()))?;
            self.database.store(&rate)?;
        }
        Ok(())
    }

    /// Stores a copy of an activity for a new project.
    fn copy_activity(&self, activity: &Object, project: &Object) -> Result<(), SaveError> {
        let new = copy(ACTIVITY, activity, &ACTIVITY_PROPERTIES)?;
        write(&new, "project", Value::Object(project.clone()))?;
        for team in items(activity, "teams")? {
            activity::link(&new, &team, true)?;
        }
        copy_meta(ACTIVITY_META, "activity", activity, &new)?;
        self.activities.save(&new)?;
        let rates = repository::activity::rates(self.database.manager()?, activity)?;
        self.copy_rates(ACTIVITY_RATE, "activity", &rates, &new)?;
        Ok(())
    }

    /// `duplicate($project, $newName)`. A project with an end gets a copy that
    /// starts there and has no end.
    ///
    /// # Errors
    ///
    /// The copy of the project or of an activity breaks a rule, or the
    /// database does not take it. What is stored before the error stays.
    pub fn duplicate(&self, project: &Object, name: &str) -> Result<Object, SaveError> {
        let new = copy(PROJECT, project, &PROJECT_PROPERTIES)?;
        write(&new, "name", Value::from(name))?;
        self.projects.set_next_number(&new)?;
        for team in items(project, "teams")? {
            link(&new, &team, true)?;
        }
        copy_meta(PROJECT_META, "project", project, &new)?;
        if let Some(end) = date_of(&project_date(project, "end")?) {
            set_date(&new, "start", DateTime::object(end))?;
            set_date(&new, "end", Value::Null)?;
        }
        self.projects.save_for_nobody(&new)?;

        let manager = self.database.manager()?;
        let rates = repository::project::rates(manager, project)?;
        self.copy_rates(PROJECT_RATE, "project", &rates, &new)?;
        for activity in repository::activity::all_of_project(manager, project)? {
            self.copy_activity(&activity, &new)?;
        }
        Ok(new)
    }
}
