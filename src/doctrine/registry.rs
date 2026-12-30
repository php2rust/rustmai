//! `doctrine`: the registry with the one entity manager of a request.

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::entity_manager_interface::object_manager_of;
use php2rs_doctrine_persistence::{
    Connection, ConnectionRegistry, ManagerRegistry, Managers, ObjectManager, ObjectRepository,
};

use super::RequestDatabase;

/// The name of the manager and of the connection.
const DEFAULT: &str = "default";

/// `doctrine`.
pub struct Registry {
    manager: Arc<dyn ObjectManager>,
}

impl Registry {
    /// The registry of a request.
    ///
    /// # Errors
    ///
    /// The server refuses the connection.
    pub fn new(database: &RequestDatabase) -> Result<Self, Thrown> {
        let manager = Arc::clone(database.manager()?);
        Ok(Self {
            manager: object_manager_of(manager),
        })
    }
}

/// The error for a name that is not "default".
fn check(name: Option<&str>) -> Result<(), Thrown> {
    match name {
        None | Some(DEFAULT) => Ok(()),
        Some(name) => {
            let message = format!("Doctrine ORM Manager named \"{name}\" does not exist.");
            Err(Thrown::new("InvalidArgumentException", message, 0))
        }
    }
}

impl ConnectionRegistry for Registry {
    fn get_default_connection_name(&self) -> String {
        DEFAULT.to_owned()
    }

    fn get_connection(&self, _: Option<&str>) -> Result<Connection, Thrown> {
        let message = "The connection is only in the entity manager.";
        Err(Thrown::new("LogicException", message, 0))
    }

    fn get_connections(&self) -> Result<Vec<(String, Connection)>, Thrown> {
        Ok(Vec::new())
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

impl ManagerRegistry for Registry {
    fn get_default_manager_name(&self) -> String {
        DEFAULT.to_owned()
    }

    fn get_manager(&self, name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        check(name)?;
        Ok(Arc::clone(&self.manager))
    }

    fn get_managers(&self) -> Result<Managers, Thrown> {
        Ok(vec![(DEFAULT.to_owned(), Arc::clone(&self.manager))])
    }

    fn reset_manager(&self, _: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        let message = "A request has only one entity manager.";
        Err(Thrown::new("LogicException", message, 0))
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        let service = "doctrine.orm.default_entity_manager";
        vec![(DEFAULT.to_owned(), service.to_owned())]
    }

    fn get_repository(
        &self,
        persistent_object: &str,
        persistent_manager_name: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        check(persistent_manager_name)?;
        self.manager.get_repository(persistent_object)
    }

    fn get_manager_for_class(&self, _: &str) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        Ok(Some(Arc::clone(&self.manager)))
    }
}
