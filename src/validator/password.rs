//! `src/Validator/Constraints/NotCurrentPassword*.php`, and the constraint of
//! Symfony for the current password.

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_password_hasher::hasher::password_hasher_factory_interface::{
    HasherSubject, PasswordHasherFactoryInterface as _,
};
use symfony_security_core::validator::constraints::UserPassword;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::Common;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use super::violate;
use crate::doctrine::entity::{read, text};
use crate::doctrine::mapping::USER;
use crate::security::password_hashers;

/// The group of the rules for a changed password.
pub const UPDATE: &str = "PasswordUpdate";
const MESSAGE: &str = "The new password must be different from the current password.";

/// `new UserPassword(groups: ['PasswordUpdate'])`.
pub fn current() -> UserPassword {
    let common = Common {
        groups: Some(vec![UPDATE.to_owned()]),
        ..Common::default()
    };
    UserPassword::new(None, None, common)
}

/// `NotCurrentPassword`: users cannot use their current password again.
#[derive(Debug, Clone, PartialEq)]
pub struct NotCurrentPassword {
    base: ConstraintBase,
}

impl NotCurrentPassword {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\NotCurrentPassword";

    /// `new NotCurrentPassword(groups: ['PasswordUpdate'])`.
    pub fn new() -> Self {
        Self {
            base: ConstraintBase::new(Some(vec![UPDATE.to_owned()]), Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

impl Default for NotCurrentPassword {
    fn default() -> Self {
        Self::new()
    }
}

symfony_validator::constraint!(NotCurrentPassword {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `NotCurrentPasswordValidator`.
pub(super) struct NotCurrentPasswordValidator;

impl ConstraintValidatorInterface for NotCurrentPasswordValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(user) = value.as_object().filter(|user| user.class() == USER) else {
            return Ok(());
        };
        let filled = |property| {
            let password = read(user, property).map(|value| text(&value));
            password.map(|password| password.filter(|password| !password.is_empty()))
        };
        let (Some(new), Some(hash)) = (filled("plainPassword")?, filled("password")?) else {
            return Ok(());
        };
        let is_same = password_hashers()
            .get_password_hasher(HasherSubject::name(USER))
            .and_then(|hasher| hasher.verify(&hash, &new, None))
            .unwrap_or(false);
        if is_same {
            violate(context, "plainPassword", MESSAGE, PhpArray::new())?;
        }
        Ok(())
    }
}
