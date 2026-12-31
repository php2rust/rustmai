//! `src/Customer/CustomerService.php`: creates, changes and deletes
//! customers.

use std::sync::Arc;
use std::sync::atomic::AtomicI64;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::write;
use crate::doctrine::mapping::CUSTOMER;
use crate::number_generator;
use crate::plugin::{Kind, Moment, Subject};
use crate::repository::customer as repository;
use crate::validator::{RuleContext, SaveError, check};

/// `CustomerService`.
pub struct CustomerService {
    rules: Arc<RuleContext>,
    validator: Arc<RecursiveValidator>,
    /// `$generatedNumbers`.
    generated: AtomicI64,
}

impl CustomerService {
    /// The service with the rules for the user of a request.
    pub const fn new(rules: Arc<RuleContext>, validator: Arc<RecursiveValidator>) -> Self {
        Self {
            rules,
            validator,
            generated: AtomicI64::new(0),
        }
    }

    fn manager(&self) -> Result<&Arc<EntityManager>, Thrown> {
        self.rules.database.manager()
    }

    /// `createNewCustomer($name)`: a customer with the values of the
    /// settings. It is not stored.
    ///
    /// # Errors
    ///
    /// The format of the number is not valid, or the database does not
    /// answer.
    pub fn create(&self, name: &str) -> Result<Object, Thrown> {
        let customer = construct(CUSTOMER, &[Value::from(name)])?;
        let setting = |name: &str| self.rules.configuration.find(name);
        let or = |value: Value, default: &str| match value {
            Value::Null => Value::from(default),
            value => value,
        };
        let timezone = or(
            setting("defaults.customer.timezone"),
            self.rules.user.timezone(),
        );
        write(&customer, "timezone", timezone)?;
        write(&customer, "country", setting("defaults.customer.country"))?;
        let language = or(setting("defaults.customer.language"), "en");
        write(&customer, "language", language)?;
        let currency = or(setting("defaults.customer.currency"), "EUR");
        write(&customer, "currency", currency)?;
        let number = self.next_number()?.map_or(Value::Null, Value::from);
        write(&customer, "number", number)?;
        self.rules.load_own_fields(&customer)?;
        Subject::new(&self.rules.database, Kind::Customer, &customer).notify(Moment::Create)?;
        Ok(customer)
    }

    /// `calculateNextCustomerNumber()`: a number that no customer has.
    fn next_number(&self) -> Result<Option<String>, Thrown> {
        let format = self.rules.configuration.find("customer.number_format");
        let manager = self.manager()?;
        let today = DateTimeFactory::for_user(&self.rules.user)?.date("now")?;
        number_generator::next(
            &format,
            "cc",
            &today,
            &self.generated,
            || repository::count(manager),
            |number| Ok(!repository::ids_with_number(manager, number)?.is_empty()),
        )
    }

    /// `saveCustomer($customer)`.
    ///
    /// # Errors
    ///
    /// The customer breaks a rule, or the database does not take it.
    pub fn save(&self, customer: &Object) -> Result<(), SaveError> {
        check(&self.validator, customer)?;
        Ok(Subject::new(&self.rules.database, Kind::Customer, customer).store()?)
    }
}

/// `deleteCustomer($customer, $replace)`.
///
/// # Errors
///
/// What a plugin or the database reports.
pub fn delete(
    database: &RequestDatabase,
    customer: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    let subject = Subject::new(database, Kind::Customer, customer);
    subject.with_other(replacement).notify(Moment::Delete)?;
    repository::delete(database.manager()?, customer, replacement)
}
