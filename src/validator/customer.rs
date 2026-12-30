//! The constraints of `src/Entity/Customer.php`, and
//! `src/Validator/Constraints/Customer*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::country::{Country, CountryOptions};
use symfony_validator::constraints::currency::Currency;
use symfony_validator::constraints::email::{Email, EmailOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::no_suspicious_characters::{
    NoSuspiciousCharacters, NoSuspiciousCharactersOptions,
};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::timezone::{Timezone, TimezoneOptions};
use symfony_validator::constraints::url::{Url, UrlOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::hex_color::HexColor;
use super::tag::NoSpecialCharacters;
use super::{RuleContext, violate};
use crate::doctrine::entity::{id_of, read, text};
use crate::repository::customer;

/// `Constraints\Customer`: another customer cannot have the same number.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CustomerConstraint {
    base: ConstraintBase,
}

impl CustomerConstraint {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\Customer";

    fn new() -> Self {
        Self {
            base: ConstraintBase::new(None, Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(CustomerConstraint {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `CustomerValidator`.
pub(super) struct CustomerValidator(pub(super) Arc<RuleContext>);

impl ConstraintValidatorInterface for CustomerValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(customer) = value.as_object() else {
            return Err(Error::unexpected_type(value, "App\\Entity\\Customer"));
        };
        let setting = "customer.rules.allow_duplicate_number";
        if self.0.configuration.find(setting).is_truthy() {
            return Ok(());
        }
        let Some(number) = text(&read(customer, "number")?) else {
            return Ok(());
        };
        let id = id_of(customer)?;
        let ids = customer::ids_with_number(self.0.database.manager()?, &number)?;
        if ids.into_iter().all(|other| Some(other) == id) {
            return Ok(());
        }
        let message = "The number %number% is already used.";
        violate(context, "number", message, php_array!["%number%" => number])
    }
}

/// The longest texts of the properties.
const LENGTHS: [(&str, i64); 21] = [
    ("number", 50),
    ("company", 100),
    ("vatId", 50),
    ("contact", 100),
    ("country", 2),
    ("currency", 3),
    ("phone", 30),
    ("fax", 30),
    ("mobile", 30),
    ("email", 75),
    ("homepage", 100),
    ("timezone", 64),
    ("addressLine1", 150),
    ("addressLine2", 150),
    ("addressLine3", 150),
    ("postCode", 20),
    ("city", 50),
    ("invoiceEmail", 75),
    ("buyerReference", 50),
    ("name", 150),
    ("language", 35),
];

/// The email addresses have the rules of HTML 5.
fn email() -> Result<Email, Error> {
    Email::new(EmailOptions {
        mode: Some(Email::VALIDATION_MODE_HTML5.to_owned()),
        ..EmailOptions::default()
    })
}

/// `Assert\Range` of a budget.
fn budget(max: Value) -> Result<Range, Error> {
    Range::new(RangeOptions {
        min: Value::Int(0),
        max,
        ..RangeOptions::default()
    })
}

/// Adds the constraints of a customer. Those of one property have the order
/// of the original.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(CustomerConstraint::new()))?;
    let mut add = |property: &str, constraint: Arc<dyn Constraint>| {
        metadata
            .add_property_constraint(property, constraint)
            .map(drop)
    };
    for property in ["name", "number"] {
        add(property, Arc::new(NoSpecialCharacters::new()))?;
    }
    for property in ["name", "country", "currency", "timezone"] {
        add(
            property,
            Arc::new(NotBlank::new(NotBlankOptions::default())),
        )?;
    }
    add("country", Arc::new(Country::new(CountryOptions::default())))?;
    add("currency", Arc::new(Currency::default_constraint()))?;
    add(
        "timezone",
        Arc::new(Timezone::new(TimezoneOptions::default())?),
    )?;
    for property in ["email", "invoiceEmail"] {
        add(property, Arc::new(email()?))?;
    }
    for (property, max) in LENGTHS {
        let min = matches!(property, "name" | "language").then_some(2);
        let length = Length::new(LengthOptions {
            min,
            max: Some(max),
            ..LengthOptions::default()
        })?;
        add(property, Arc::new(length))?;
    }
    add(
        "language",
        Arc::new(NotBlank::new(NotBlankOptions::default())),
    )?;
    add("homepage", Arc::new(Url::new(UrlOptions::default())))?;
    let characters = NoSuspiciousCharacters::new(NoSuspiciousCharactersOptions::default());
    add("homepage", Arc::new(characters))?;
    add("color", Arc::new(HexColor::new()))?;
    add("budget", Arc::new(budget(Value::Float(900_000_000_000.0))?))?;
    add("timeBudget", Arc::new(budget(Value::Int(2_145_600_000))?))?;
    for property in ["visible", "billable", "budget", "timeBudget"] {
        add(property, Arc::new(NotNull::default_constraint()))?;
    }
    Ok(())
}
