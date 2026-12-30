//! `src/User/TeamService.php`: creates and changes teams.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::TEAM;
use crate::validator::{SaveError, check};

/// `TeamService`.
pub struct TeamService {
    database: Arc<RequestDatabase>,
    validator: Arc<RecursiveValidator>,
}

impl TeamService {
    /// The service with the rules for the user of a request.
    pub const fn new(database: Arc<RequestDatabase>, validator: Arc<RecursiveValidator>) -> Self {
        Self {
            database,
            validator,
        }
    }

    /// `createNewTeam($name)`. The team is not stored.
    ///
    /// # Errors
    ///
    /// The entity cannot be made.
    pub fn create(name: &str) -> Result<Object, Thrown> {
        construct(TEAM, &[Value::from(name)])
    }

    /// `saveTeam($team)`.
    ///
    /// # Errors
    ///
    /// The team breaks a rule, or the database does not take it.
    pub fn save(&self, team: &Object) -> Result<(), SaveError> {
        check(&self.validator, team)?;
        Ok(self.database.store(team)?)
    }
}
