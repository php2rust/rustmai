//! `src/Customer/CustomerService.php`: creates, changes and deletes
//! customers.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{text, write};
use crate::doctrine::mapping::CUSTOMER;
use crate::number_generator;
use crate::repository::customer as repository;
use crate::validator::{RuleContext, SaveError, check};

/// How many numbers that exist the service skips for a new customer.
const SKIPPED_NUMBERS: i64 = 100;

/// `CustomerService`.
pub struct CustomerService {
    rules: Arc<RuleContext>,
    validator: Arc<RecursiveValidator>,
}

/// The number for a customer that is the `count`th one.
fn number(format: &str, date: &DateTimeImmutable, count: i64) -> Result<String, Thrown> {
    let part = |format: &str| date.format(format);
    let sum = |format: &str, increase: i64| {
        let number: i64 = part(format).parse().unwrap_or_default();
        number.saturating_add(increase).to_string()
    };
    number_generator::generate(format, |name, increase| {
        Some(match name {
            "Y" => part("Y"),
            "y" => part("y"),
            "M" => part("m"),
            "m" => part("n"),
            "D" => part("d"),
            "d" => part("j"),
            "YY" => sum("Y", increase),
            "yy" => sum("y", increase),
            "MM" => sum("m", increase),
            "DD" => sum("d", increase),
            "cc" => count.saturating_add(increase).to_string(),
            _ => return None,
        })
    })
}

impl CustomerService {
    /// The service with the rules for the user of a request.
    pub const fn new(rules: Arc<RuleContext>, validator: Arc<RecursiveValidator>) -> Self {
        Self { rules, validator }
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
        Ok(customer)
    }

    /// `calculateNextCustomerNumber()`: a number that no customer has.
    fn next_number(&self) -> Result<Option<String>, Thrown> {
        let format = self.rules.configuration.find("customer.number_format");
        let Some(format) = text(&format).filter(|format| !format.is_empty() && format != "0")
        else {
            return Ok(None);
        };
        let manager = self.manager()?;
        // The numbers are texts, so the database cannot give the highest one.
        let count = repository::count(manager)?;
        let today = DateTimeFactory::for_user(&self.rules.user)?.date("now")?;
        for skipped in 0..=SKIPPED_NUMBERS {
            let number = number(&format, &today, count + 1 + skipped)?;
            if repository::ids_with_number(manager, &number)?.is_empty() {
                return Ok(Some(number));
            }
        }
        Ok(None)
    }

    /// `saveCustomer($customer)`.
    ///
    /// # Errors
    ///
    /// The customer breaks a rule, or the database does not take it.
    pub fn save(&self, customer: &Object) -> Result<(), SaveError> {
        check(&self.validator, customer)?;
        Ok(self.store(customer)?)
    }

    /// `CustomerRepository::saveCustomer($customer)`: without the rules.
    ///
    /// # Errors
    ///
    /// The database does not take the customer.
    pub fn store(&self, customer: &Object) -> Result<(), Thrown> {
        let manager = self.manager()?;
        manager.persist(customer)?;
        run_now(manager.flush())
    }

    /// `deleteCustomer($customer, $replace)`: the projects go to another
    /// customer, if there is one.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn delete(&self, customer: &Object, replacement: Option<&Object>) -> Result<(), Thrown> {
        repository::delete(self.manager()?, customer, replacement)
    }
}
