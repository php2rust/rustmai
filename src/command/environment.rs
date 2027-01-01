//! The services for a command.

use std::env;
use std::sync::Arc;

use php2rs_compatibility_tools::value::Object;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_console::ConsoleError;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_routing::request_context::RequestContext;

use super::{Result, failure, invalid, runtime};
use crate::config::Config;
use crate::locales;
use crate::repository::user::find_by_identifier;
use crate::services::{Application, Services};
use crate::user::User;
use crate::user::service::UserService;

/// The address of the server when `DEFAULT_URI` is not set.
const DEFAULT_URI: &str = "http://localhost";

/// The services of the application, without a client.
pub struct Environment {
    pub services: Arc<Services>,
    pub request: RequestHandle,
}

/// The settings of the process, with the address in `DEFAULT_URI`.
pub fn config() -> Result<Config> {
    let mut config = Config::from_env().map_err(runtime)?;
    let uri = env::var("DEFAULT_URI").unwrap_or_default();
    let uri = Some(uri).filter(|uri| !uri.is_empty());
    config.default_uri = Some(uri.unwrap_or_else(|| DEFAULT_URI.to_owned()));
    Ok(config)
}

impl Environment {
    /// The services with the settings of the process. The links in the texts
    /// start with the address in `DEFAULT_URI`.
    ///
    /// # Errors
    ///
    /// The settings are not valid, or the database does not answer.
    pub fn new() -> Result<Self> {
        let application = Application::new(config()?);
        let application = application.map_err(runtime)?;
        let services = Services::new(Arc::new(application)).map_err(failure)?;
        let uri = services.config().default_uri.clone().unwrap_or_default();
        let context = RequestContext::from_uri(uri.as_bytes(), b"localhost", b"http", 80, 443);
        services.router.context().with_mut(|known| *known = context);
        let request = Request::create(&uri).map_err(|error| invalid(error.to_string()))?;
        let request = RequestHandle::new(request);
        services.request_stack.push(request.clone());
        let services = Arc::new(services);
        services.database.set_services(&services);
        Ok(Self { services, request })
    }

    /// `doctrine.orm.entity_manager`.
    pub fn manager(&self) -> Result<&Arc<EntityManager>> {
        self.services
            .database
            .manager()
            .map_err(ConsoleError::Thrown)
    }

    /// `UserService`. Nobody is signed in.
    pub fn user_service(&self) -> Result<UserService> {
        let nobody = User::guest(locales::DEFAULT);
        self.services
            .user_service(&self.request, &nobody)
            .map_err(failure)
    }

    /// `saveUser($user)`, for a change that no rule can refuse.
    pub fn save_user(&self, user: &Object) -> Result<()> {
        let result = self.user_service()?.save(user);
        result.map_err(|error| ConsoleError::Thrown(error.into_thrown()))
    }

    /// `findUserByName($name)`.
    pub fn find_user(&self, name: &str) -> Result<Option<Object>> {
        find_by_identifier(self.manager()?, name).map_err(ConsoleError::Thrown)
    }

    /// `findUserByUsernameOrThrowException($name)`.
    pub fn user(&self, name: &str) -> Result<Object> {
        self.find_user(name)?.ok_or_else(|| {
            invalid(format!(
                "User identified by \"{name}\" username does not exist."
            ))
        })
    }
}
