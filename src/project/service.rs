//! `src/Project/ProjectService.php`: creates, changes and deletes projects.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use super::link;
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{id_of, write};
use crate::doctrine::mapping::{PROJECT, TEAM};
use crate::number_generator;
use crate::repository::project as repository;
use crate::validator::{RuleContext, SaveError, check};

/// `ProjectService`.
pub struct ProjectService {
    rules: Arc<RuleContext>,
    validator: Arc<RecursiveValidator>,
}

impl ProjectService {
    /// The service with the rules for the user of a request.
    pub const fn new(rules: Arc<RuleContext>, validator: Arc<RecursiveValidator>) -> Self {
        Self { rules, validator }
    }

    fn manager(&self) -> Result<&Arc<EntityManager>, Thrown> {
        self.rules.database.manager()
    }

    /// `createNewProject($customer)`: a project with the next number. It is
    /// not stored.
    ///
    /// # Errors
    ///
    /// The format of the number is not valid, or the database does not
    /// answer.
    pub fn create(&self, customer: Option<&Object>) -> Result<Object, Thrown> {
        let project = construct(PROJECT, &[])?;
        let number = self.next_number()?.map_or(Value::Null, Value::from);
        write(&project, "number", number)?;
        if let Some(customer) = customer {
            write(&project, "customer", Value::Object(customer.clone()))?;
        }
        Ok(project)
    }

    /// `calculateNextProjectNumber()`: a number that no project has.
    fn next_number(&self) -> Result<Option<String>, Thrown> {
        let format = self.rules.configuration.find("project.number_format");
        let manager = self.manager()?;
        let today = DateTimeFactory::for_user(&self.rules.user)?.date("now")?;
        number_generator::next(
            &format,
            "pc",
            &today,
            || repository::count(manager),
            |number| Ok(!repository::ids_with_number(manager, number)?.is_empty()),
        )
    }

    /// The teams of the user get a new project, if the settings say so.
    fn copy_teams(&self, project: &Object) -> Result<(), Thrown> {
        let setting = self
            .rules
            .configuration
            .find("project.copy_teams_on_create");
        if !matches!(setting, Value::Bool(true)) {
            return Ok(());
        }
        let manager = self.manager()?;
        for team in &self.rules.viewer.teams {
            if let Some(team) = run_now(manager.find(TEAM, team.id.into()))? {
                link(project, &team, true)?;
            }
        }
        Ok(())
    }

    /// `saveProject($project, $context)`.
    ///
    /// # Errors
    ///
    /// The project breaks a rule, or the database does not take it.
    pub fn save(&self, project: &Object) -> Result<(), SaveError> {
        check(&self.validator, project)?;
        if id_of(project)?.is_none() {
            self.copy_teams(project)?;
        }
        Ok(self.rules.database.store(project)?)
    }

    /// `deleteProject($project, $replace)`: the records and the activities go
    /// to another project, if there is one.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn delete(&self, project: &Object, replacement: Option<&Object>) -> Result<(), Thrown> {
        repository::delete(self.manager()?, project, replacement)
    }
}
