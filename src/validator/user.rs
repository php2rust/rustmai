//! The constraints of `src/Entity/User.php`, and
//! `src/Validator/Constraints/User*.php` and `PasswordPolicy*.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::email::{Email, EmailOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::password_strength::{
    PasswordStrength, PasswordStrengthOptions, PasswordStrengthValidator,
};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::hex_color::HexColor;
use super::role::KnownRoles;
use super::tag::NoSpecialCharacters;
use super::{url, violate};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id_of, read, text};
use crate::doctrine::mapping::USER;

/// The groups of the rules for the names of a user.
const PROFILE: [&str; 3] = ["Registration", "UserCreate", "Profile"];
/// The groups of `#[Constraints\User]`.
const ACCOUNT: [&str; 4] = ["UserCreate", "Registration", "Default", "Profile"];
/// The groups in which a password is necessary.
const NEW_PASSWORD: [&str; 3] = ["Registration", "PasswordUpdate", "UserCreate"];
/// The groups that check a password.
const PASSWORD: [&str; 5] = [
    "Registration",
    "PasswordUpdate",
    "UserCreate",
    "ResetPassword",
    "ChangePassword",
];

fn groups(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

fn common(names: &[&str]) -> Common {
    Common {
        groups: Some(groups(names)),
        ..Common::default()
    }
}

/// `Constraints\User`: a name or an address belongs to only one user, and it
/// is also not the address or the name of another one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct UserRules {
    base: ConstraintBase,
}

impl UserRules {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\User";

    fn new() -> Self {
        Self {
            base: ConstraintBase::new(Some(groups(&ACCOUNT)), Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(UserRules {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// `UserValidator`.
pub(super) struct UserValidator(pub(super) Arc<RequestDatabase>);

impl UserValidator {
    /// Whether another user has this value in the property.
    fn is_used(&self, user: &Object, property: &str, value: &str) -> Result<bool, Error> {
        let criteria = php_array![property => value];
        let repository = self.0.manager()?.get_repository(USER)?;
        let found = run_now(repository.find_one_by(&criteria, None))?;
        Ok(match found {
            Some(other) => id_of(&other)? != id_of(user)?,
            None => false,
        })
    }
}

impl ConstraintValidatorInterface for UserValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(user) = value.as_object() else {
            return Ok(());
        };
        for (field, rules) in [
            (
                "email",
                [
                    ("email", "The email is already used."),
                    ("username", "An equal username is already used."),
                ],
            ),
            (
                "username",
                [
                    ("email", "An equal email is already used."),
                    ("username", "The username is already used."),
                ],
            ),
        ] {
            let Some(value) = text(&read(user, field)?) else {
                continue;
            };
            for (property, message) in rules {
                if self.is_used(user, property, &value)? {
                    violate(context, field, message, PhpArray::new())?;
                }
            }
        }
        Ok(())
    }
}

/// `PasswordPolicy`: a password has the strength of the settings.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PasswordPolicy {
    base: ConstraintBase,
}

impl PasswordPolicy {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\PasswordPolicy";

    fn new() -> Self {
        Self {
            base: ConstraintBase::new(Some(groups(&PASSWORD)), Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(PasswordPolicy {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Property)
    }
});

/// `PasswordPolicyValidator`.
pub(super) struct PasswordPolicyValidator(pub(super) SystemConfiguration);

impl ConstraintValidatorInterface for PasswordPolicyValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let score = to_int(&self.0.find("user.password_strength"));
        let is_empty = text(value).is_none_or(|password| password.is_empty());
        if is_empty || score < PasswordStrength::STRENGTH_WEAK {
            return Ok(());
        }
        let strength = PasswordStrength::new(PasswordStrengthOptions {
            min_score: Some(score.min(PasswordStrength::STRENGTH_VERY_STRONG)),
            ..PasswordStrengthOptions::default()
        })?;
        PasswordStrengthValidator::new(None).validate(value, &strength, context)
    }
}

/// `#[Assert\Length]`.
fn length(min: Option<i64>, max: i64, common: Common) -> Result<Arc<dyn Constraint>, Error> {
    let length = Length::new(LengthOptions {
        min,
        max: Some(max),
        common,
        ..LengthOptions::default()
    })?;
    Ok(Arc::new(length))
}

/// `#[Assert\NotBlank]`.
fn not_blank(names: &[&str]) -> Arc<dyn Constraint> {
    Arc::new(NotBlank::new(NotBlankOptions {
        common: common(names),
        ..NotBlankOptions::default()
    }))
}

/// Adds the constraints of a user. Those of one property have the order of
/// the original.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("username")))?;
    metadata.add_constraint(Arc::new(UniqueEntity::new("email")))?;
    metadata.add_constraint(Arc::new(UserRules::new()))?;
    let slash = Regex::new(RegexOptions {
        pattern: Some("/\\//".to_owned()),
        r#match: Some(false),
        common: common(&PROFILE),
        ..RegexOptions::default()
    })?;
    let email = Email::new(EmailOptions {
        mode: Some(Email::VALIDATION_MODE_HTML5.to_owned()),
        common: common(&PROFILE),
        ..EmailOptions::default()
    })?;
    let any = Common::default;
    let constraints: [(&str, Arc<dyn Constraint>); 22] = [
        ("alias", length(None, 60, any())?),
        ("alias", Arc::new(NoSpecialCharacters::new())),
        ("title", length(None, 50, any())?),
        ("title", Arc::new(NoSpecialCharacters::new())),
        ("avatar", Arc::new(url())),
        ("avatar", length(None, 255, any())?),
        ("memberships", Arc::new(NotNull::default_constraint())),
        ("auth", length(None, 20, any())?),
        ("username", not_blank(&PROFILE)),
        ("username", Arc::new(slash)),
        ("username", length(Some(2), 64, common(&PROFILE))?),
        ("username", Arc::new(NoSpecialCharacters::new())),
        ("email", not_blank(&PROFILE)),
        ("email", length(Some(2), 180, any())?),
        ("email", Arc::new(email)),
        ("accountNumber", Arc::new(NoSpecialCharacters::new())),
        ("accountNumber", length(None, 30, any())?),
        ("plainPassword", not_blank(&NEW_PASSWORD)),
        ("plainPassword", length(Some(8), 60, common(&PASSWORD))?),
        ("plainPassword", Arc::new(PasswordPolicy::new())),
        ("color", Arc::new(HexColor::new())),
        ("roles", Arc::new(KnownRoles::new("RolesUpdate"))),
    ];
    for (property, constraint) in constraints {
        metadata.add_property_constraint(property, constraint)?;
    }
    Ok(())
}
