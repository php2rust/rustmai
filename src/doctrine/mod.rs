//! Doctrine and the database (`config/packages/doctrine.yaml`).

pub mod entity;
mod functions;
pub mod getters;
pub mod mapping;
pub mod methods;
pub mod registry;
mod security_notification;
mod security_signature;

use std::fmt::Display;
use std::sync::{Arc, OnceLock, Weak};

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::driver::poll_now;
use php2rs_doctrine_dbal::tools::DsnParser;
use php2rs_doctrine_dbal::types::{
    DateTimeUtcImmutableType, DateTimeUtcType, TypeArgument, TypeProvider, TypeRegistry,
};
use php2rs_doctrine_dbal::{Connection, DriverManager, ParameterTypes};
use php2rs_doctrine_orm::cache::pool::ArrayAdapter;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface as _;
use php2rs_doctrine_orm::events;
use php2rs_doctrine_orm::exception::from_dbal;
use php2rs_doctrine_orm::mapping::UnderscoreNamingStrategy;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::run_now::run_now;

use self::security_notification::SecurityNotificationSubscriber;
use self::security_signature::UserSecuritySignatureSubscriber;
use crate::configuration::SystemConfiguration;
use crate::mail::notification::SecurityNotificationMailer;
use crate::plugin::plugin_entities;
use crate::services::Services;
use crate::timesheet::calculators::TimesheetSubscriber;
use crate::timesheet::record;
use crate::{access_token, activity, customer, project, role, tag, team, user};

pub(crate) fn exception(error: impl Display) -> Thrown {
    Thrown::new("Doctrine\\DBAL\\Exception", error.to_string(), 0)
}

/// The database that `DATABASE_URL` names, and the configuration of its
/// entity managers, which keeps the metadata and the parsed DQL.
pub struct Database {
    parameters: PhpArray,
    configuration: Configuration,
    types: Arc<dyn TypeProvider>,
}

impl Database {
    /// The database for a URL. No connection is opened.
    ///
    /// # Errors
    ///
    /// The URL is not for MySQL or MariaDB, or the mapping is not valid.
    pub fn new(url: &str) -> Result<Self, Thrown> {
        let mut parameters = DsnParser::new([("mysql", "pdo_mysql"), ("mariadb", "pdo_mysql")])
            .parse(url.as_bytes())
            .map_err(exception)?;
        let driver = parameters.get(&Key::from("driver"));
        if driver.and_then(Value::to_php_string).as_deref() != Some(b"pdo_mysql") {
            return Err(exception("DATABASE_URL is not a MySQL or MariaDB URL"));
        }
        if !parameters.contains_key(&Key::from("charset")) {
            parameters.insert("charset", Value::from("utf8mb4"));
        }

        mapping::register();
        getters::register();
        record::register();
        customer::register();
        project::register();
        activity::register();
        tag::register();
        user::entity::register();
        role::register();
        access_token::register();
        crate::export::template::register();
        crate::invoice::register();
        team::register();
        methods::register();
        crate::own_field::register();
        for entity in plugin_entities() {
            (entity.methods)();
        }
        mapping::declare_for_symfony();
        let configuration = Configuration::new();
        let driver = AttributeDriver::new(mapping::paths(), true)?;
        configuration.set_metadata_driver_impl(Arc::new(driver));
        configuration.set_naming_strategy(Arc::new(UnderscoreNamingStrategy::default()));
        configuration.enable_native_lazy_objects(true)?;
        functions::register(&configuration);
        configuration.set_metadata_cache(Arc::new(ArrayAdapter::new()));
        configuration.set_query_cache(Arc::new(ArrayAdapter::new()));
        // The database has all dates in UTC, for each time zone of the server.
        let types = TypeRegistry::with_types([
            (
                "datetime".to_owned(),
                TypeArgument::Instance(Arc::new(DateTimeUtcType)),
            ),
            (
                "datetime_immutable".to_owned(),
                TypeArgument::Instance(Arc::new(DateTimeUtcImmutableType)),
            ),
        ])
        .map_err(exception)?;
        Ok(Self {
            parameters,
            configuration,
            types: Arc::new(types),
        })
    }

    /// A connection parameter as text.
    fn parameter(&self, name: &str) -> Option<String> {
        let value = self.parameters.get(&Key::from(name))?.to_php_string()?;
        Some(value.to_string_lossy().into_owned())
    }

    /// `kimai:install`: makes the database if the server does not have it,
    /// and gives its name then.
    ///
    /// # Errors
    ///
    /// The server refuses the connection, or the user cannot make a database.
    pub fn create(&self) -> Result<Option<String>, Thrown> {
        let manager = self.entity_manager()?;
        if rows(manager.get_connection(), "SELECT 1", &PhpArray::new()).is_ok() {
            return Ok(None);
        }
        let name = self
            .parameter("dbname")
            .filter(|name| !name.is_empty())
            .ok_or_else(|| exception("DATABASE_URL has no name of a database"))?;
        let mut parameters = self.parameters.clone();
        parameters.remove(&Key::from("dbname"));
        let server =
            DriverManager::get_connection(parameters, None).map_err(|error| from_dbal(&error))?;
        let identifier = poll_now(server.quote_single_identifier(&name))
            .ok_or_else(|| exception("the connection is not synchronous"))?
            .map_err(|error| from_dbal(&error))?;
        let sql = format!(
            "CREATE DATABASE {identifier} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
        );
        let types = ParameterTypes::default();
        poll_now(server.execute_statement(&sql, &PhpArray::new(), &types))
            .ok_or_else(|| exception("the connection is not synchronous"))?
            .map_err(|error| from_dbal(&error))?;
        Ok(Some(name))
    }

    /// A new entity manager. It is not connected.
    ///
    /// # Errors
    ///
    /// The parameters of the connection are not valid.
    pub fn entity_manager(&self) -> Result<Arc<EntityManager>, Thrown> {
        let mut configuration = php2rs_doctrine_dbal::Configuration::new();
        configuration.set_type_provider(Arc::clone(&self.types));
        let connection =
            DriverManager::get_connection(self.parameters.clone(), Some(configuration))
                .map_err(|error| from_dbal(&error))?;
        let configuration = self.configuration.clone();
        let manager = EntityManager::create(Arc::new(connection), configuration, None)?;
        let events = manager.get_event_manager();
        events.add_event_listener(
            &[events::ON_FLUSH],
            Arc::new(UserSecuritySignatureSubscriber),
        );
        Ok(manager)
    }

    /// A new entity manager with a new connection.
    fn connect(&self) -> Result<Arc<EntityManager>, Thrown> {
        let manager = self.entity_manager()?;
        run_now(manager.connect())?;
        Ok(manager)
    }

    /// The connection of the session handler: the DSN for PDO, the user and
    /// the password.
    pub fn pdo(&self) -> (String, Option<String>, Option<String>) {
        let parameters: Vec<String> = ["host", "port", "dbname", "charset"]
            .into_iter()
            .filter_map(|name| Some(format!("{name}={}", self.parameter(name)?)))
            .collect();
        let dsn = format!("mysql:{}", parameters.join(";"));
        (dsn, self.parameter("user"), self.parameter("password"))
    }
}

/// `Connection::fetchAllAssociative($sql, $parameters)`.
///
/// # Errors
///
/// What the database reports.
pub fn rows(
    connection: &Connection,
    sql: &str,
    parameters: &PhpArray,
) -> Result<Vec<PhpArray>, Thrown> {
    let types = ParameterTypes::default();
    poll_now(connection.fetch_all_associative(sql, parameters, &types))
        .ok_or_else(|| exception("the connection is not synchronous"))?
        .map_err(|error| from_dbal(&error))
}

/// The entity manager of one request. It connects when it is first used.
pub struct RequestDatabase {
    database: Arc<Database>,
    manager: OnceLock<Result<Arc<EntityManager>, Thrown>>,
    services: OnceLock<Weak<Services>>,
}

impl RequestDatabase {
    /// The entity manager of a new request.
    pub const fn new(database: Arc<Database>) -> Self {
        Self {
            database,
            manager: OnceLock::new(),
            services: OnceLock::new(),
        }
    }

    /// Lets the events of the plugins find the services of the request.
    pub(crate) fn set_services(&self, services: &Arc<Services>) {
        self.services.get_or_init(|| Arc::downgrade(services));
    }

    /// The services of the request or of the console command.
    pub fn services(&self) -> Option<Arc<Services>> {
        self.services.get().and_then(Weak::upgrade)
    }

    /// `doctrine.orm.entity_manager`.
    ///
    /// # Errors
    ///
    /// The server refuses the connection.
    pub fn manager(&self) -> Result<&Arc<EntityManager>, Thrown> {
        self.manager
            .get_or_init(|| self.database.connect())
            .as_ref()
            .map_err(Thrown::clone)
    }

    /// Adds the calculators that work with these settings.
    ///
    /// # Errors
    ///
    /// The server refuses the connection.
    pub fn listen(&self, configuration: &SystemConfiguration) -> Result<(), Thrown> {
        let subscriber = Arc::new(TimesheetSubscriber::new(configuration));
        let events = self.manager()?.get_event_manager();
        events.add_event_listener(&[events::ON_FLUSH], subscriber);
        Ok(())
    }

    /// Tells the users about the changes of their accounts.
    ///
    /// # Errors
    ///
    /// The server refuses the connection.
    pub fn listen_for_accounts(
        &self,
        mailer: &Arc<SecurityNotificationMailer>,
    ) -> Result<(), Thrown> {
        let subscriber = Arc::new(SecurityNotificationSubscriber::new(mailer));
        let events = self.manager()?.get_event_manager();
        events.add_event_listener(&[events::ON_FLUSH, events::POST_FLUSH], subscriber);
        Ok(())
    }

    /// `Connection::executeStatement($sql, $parameters)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn execute(&self, sql: &str, parameters: &PhpArray) -> Result<i64, Thrown> {
        execute(self.manager()?, sql, parameters)
    }

    /// Stores an entity.
    ///
    /// # Errors
    ///
    /// The database does not take the entity.
    pub fn store(&self, entity: &Object) -> Result<(), Thrown> {
        let manager = self.manager()?;
        manager.persist(entity)?;
        run_now(manager.flush())
    }

    /// Deletes an entity.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn remove(&self, entity: &Object) -> Result<(), Thrown> {
        let manager = self.manager()?;
        run_now(manager.remove(entity))?;
        run_now(manager.flush())
    }

    /// [`rows`] for the connection of the request.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn rows(&self, sql: &str, parameters: &PhpArray) -> Result<Vec<PhpArray>, Thrown> {
        rows(self.manager()?.get_connection(), sql, parameters)
    }

    /// `Connection::fetchAllKeyValue($sql)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn key_value(&self, sql: &str) -> Result<PhpArray, Thrown> {
        let (parameters, types) = (PhpArray::default(), ParameterTypes::default());
        let connection = self.manager()?.get_connection();
        poll_now(connection.fetch_all_key_value(sql, &parameters, &types))
            .ok_or_else(|| exception("the connection is not synchronous"))?
            .map_err(|error| from_dbal(&error))
    }
}

/// `Connection::executeStatement($sql, $parameters)`.
///
/// # Errors
///
/// What the database reports.
pub fn execute(manager: &EntityManager, sql: &str, parameters: &PhpArray) -> Result<i64, Thrown> {
    let types = ParameterTypes::default();
    poll_now(
        manager
            .get_connection()
            .execute_statement(sql, parameters, &types),
    )
    .ok_or_else(|| exception("the connection is not synchronous"))?
    .map_err(|error| from_dbal(&error))
}
