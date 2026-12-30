//! `src/Activity/ActivityService.php`: creates and changes activities.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::write;
use crate::doctrine::mapping::ACTIVITY;
use crate::number_generator;
use crate::repository::activity as repository;
use crate::validator::{RuleContext, SaveError, check};

/// `ActivityService`.
pub struct ActivityService {
    rules: Arc<RuleContext>,
    validator: Arc<RecursiveValidator>,
}

impl ActivityService {
    /// The service with the rules for the user of a request.
    pub const fn new(rules: Arc<RuleContext>, validator: Arc<RecursiveValidator>) -> Self {
        Self { rules, validator }
    }

    /// `createNewActivity($project)`: an activity with the next number. It is
    /// not stored.
    ///
    /// # Errors
    ///
    /// The format of the number is not valid, or the database does not
    /// answer.
    pub fn create(&self, project: Option<&Object>) -> Result<Object, Thrown> {
        let activity = construct(ACTIVITY, &[])?;
        let number = self.next_number()?.map_or(Value::Null, Value::from);
        write(&activity, "number", number)?;
        if let Some(project) = project {
            write(&activity, "project", Value::Object(project.clone()))?;
        }
        Ok(activity)
    }

    /// `calculateNextActivityNumber()`: a number that no activity has.
    fn next_number(&self) -> Result<Option<String>, Thrown> {
        let format = self.rules.configuration.find("activity.number_format");
        let manager = self.rules.database.manager()?;
        let today = DateTimeFactory::for_user(&self.rules.user)?.date("now")?;
        number_generator::next(
            &format,
            "ac",
            &today,
            || repository::count(manager),
            |number| Ok(!repository::ids_with_number(manager, number)?.is_empty()),
        )
    }

    /// `saveActivity($activity)`.
    ///
    /// # Errors
    ///
    /// The activity breaks a rule, or the database does not take it.
    pub fn save(&self, activity: &Object) -> Result<(), SaveError> {
        check(&self.validator, activity)?;
        Ok(self.rules.database.store(activity)?)
    }
}
